//! The Data file (ADR-0055): what is in it, whether one is taken, and what of
//! it wins over what the Host holds. All of it pure: the bytes come from, and
//! go to, whoever reads and writes files.
//!
//! The file holds Addon addresses and, when asked for, credentials. So no type
//! here prints what it holds, and a refusal names a field and never a value.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::addon::{Addon, AddonId, Manifest, ManifestUrl, MAX_ITEMS, MAX_STRING_LEN};
use crate::preferences::{
    FeaturedCatalog, LanguageList, Preferences, StreamBuffer, SubtitleColor, SubtitleScale,
    TorrentCache, UpNextPlayback,
};
use crate::profile::{AccountProfile, ProfileId};
use crate::progress::{TitleCard, TitleStub, WatchProgress};
use crate::request::{CatalogRef, TitleRef, UnjudgedPair, VideoRef};
use crate::secret::{CredentialKind, TmdbKey};
use crate::store::ProfileData;
use crate::title_link::TitleLink;
use crate::tmdb::TmdbId;

/// The format this Host writes, and the newest it reads.
pub const DATA_FILE_FORMAT: u32 = 2;

/// The largest Data file the Host writes or reads.
pub const MAX_DATA_FILE_BYTES: usize = 64 * 1024 * 1024;

/// What says a JSON document is a Data file.
const KIND: &str = "streamingapp/data";

/// The most Watch progress entries, and Title links, one file may carry.
const MAX_ENTRIES: usize = 100_000;

/// The most Account profiles one file may name, or carry the data of.
const MAX_PROFILES: usize = 100;

/// The end of the year 9999: a later stamp would win every merge for ever.
const MAX_STAMP: i64 = 253_402_300_799_999;

/// Why a Data file was not written or not taken. Whatever it is, nothing of the
/// Host's was changed, except where it says so.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DataFileError {
    #[error("the file is larger than {limit} bytes")]
    TooLarge { limit: usize },
    #[error("that is not a Data file")]
    NotOurs,
    #[error("the file has format {format}; this Host reads up to {supported}")]
    NewerFormat { format: u64, supported: u32 },
    #[error("the file's {field} is not usable")]
    Invalid { field: String },
    #[error("nothing is imported while something plays")]
    Playing,
    #[error("choose who is watching first")]
    NoProfileOpen,
    #[error("Stremio did not accept the PIN")]
    PinNotAccepted,
    #[error("Stremio could not be reached")]
    NeedsInternet,
    #[error("Stremio's profile list could not be read")]
    ListUnread,
    #[error("sign in again before exporting the Stremio sign-in")]
    SignInAgain,
    #[error("the account changed since the export began")]
    AccountChanged,
    #[error("that PIN is already being checked")]
    CheckRunning,
    #[error("the file could not be read: {detail}")]
    Unreadable { detail: String },
    #[error("the file could not be written: {detail}")]
    Unwritable { detail: String },
    #[error("the copy of what was there could not be written: {detail}")]
    Copy { detail: String },
    #[error("the {credential} could not be read or kept")]
    Secret { credential: &'static str },
    #[error("{detail}")]
    Store { detail: String },
    /// The one case where something did change.
    #[error("the import failed and the {credential} could not be put back")]
    CredentialNotRestored { credential: &'static str },
}

/// A written Data file.
#[derive(Clone, PartialEq, Eq)]
pub struct Exported(Vec<u8>);

impl Exported {
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

impl std::fmt::Debug for Exported {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Exported({} bytes)", self.0.len())
    }
}

/// What a Data file says it carries, told before anything is written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DataSummary {
    pub format: u32,
    pub app_version: String,
    /// When it was written, in milliseconds since the Unix epoch.
    pub exported_at: i64,
    pub addons: usize,
    /// How many Videos it has Watch progress in.
    pub videos: usize,
    pub tmdb_key: bool,
    pub stremio_sign_in: bool,
    /// The names of the profiles whose data it holds, an unnamed main's empty;
    /// `None` for a file that names none and goes into the Open profile.
    pub profiles: Option<Vec<String>>,
    /// The copy kept before an import: it puts Watch progress back as it was.
    pub copy: bool,
}

/// A Data file that was judged and found usable.
pub struct DataFile {
    format: u32,
    app_version: String,
    exported_at: i64,
    pub(crate) preferences: Preferences,
    pub(crate) addons: Vec<Addon>,
    pub(crate) watch: Vec<WatchProgress>,
    pub(crate) title_links: Vec<TitleLink>,
    pub(crate) credentials: Vec<(CredentialKind, String)>,
    pub(crate) named: Option<Named>,
    pub(crate) copy: bool,
}

/// A file that says whose data it holds. Its `preferences`, above, are the
/// device's, and its `addons` and `watch` are empty.
pub(crate) struct Named {
    /// The account's main id; `None` on a Host that never had one.
    pub(crate) account: Option<ProfileId>,
    /// The account's list, so that an import can ask who is watching offline.
    pub(crate) listed: Vec<AccountProfile>,
    pub(crate) profiles: Vec<ProfileData>,
}

impl std::fmt::Debug for DataFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DataFile")
            .field("summary", &self.summary())
            .finish_non_exhaustive()
    }
}

/// The preferences as the file spells them. A preference the file does not
/// name is the default.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct FiledPreferences {
    subtitle_languages: Vec<String>,
    audio_languages: Vec<String>,
    subtitle_color: String,
    subtitle_scale: f64,
    stream_buffer: FiledBuffer,
    torrent_cache: u64,
    up_next_playback: String,
    autoplay: bool,
    arm_enabled: bool,
    show_addon_text: bool,
    show_cast: bool,
    show_more_like_this: bool,
    featured_catalog: Option<FeaturedCatalog>,
    metadata_source: Option<AddonId>,
}

#[derive(Serialize, Deserialize)]
struct FiledBuffer {
    seconds: u64,
    megabytes: u64,
}

impl Default for FiledPreferences {
    fn default() -> Self {
        Self::of(&Preferences::default())
    }
}

impl FiledPreferences {
    fn of(preferences: &Preferences) -> Self {
        // No `..`: a new preference does not compile until it is put in the
        // file or left out here on purpose.
        let Preferences {
            subtitle_languages,
            audio_languages,
            subtitle_color,
            subtitle_scale,
            stream_buffer,
            torrent_cache,
            up_next_playback,
            autoplay,
            arm_enabled,
            show_addon_text,
            show_cast,
            show_more_like_this,
            featured_catalog,
            metadata_source,
            // This Host's own record of when its kept Titles became stale.
            metadata_source_changed_at: _,
            // Permission about one account on one Host, not data: a file
            // carries none, and an import keeps what is held (ADR-0060 §1).
            addon_sync: _,
            // This device's, like its ceilings: an import keeps what is held.
            mode: _,
        } = preferences;
        let tags = |list: &LanguageList| list.iter().map(ToString::to_string).collect();

        Self {
            subtitle_languages: tags(subtitle_languages),
            audio_languages: tags(audio_languages),
            subtitle_color: subtitle_color.as_str().to_owned(),
            subtitle_scale: subtitle_scale.value(),
            stream_buffer: FiledBuffer {
                seconds: stream_buffer.seconds(),
                megabytes: stream_buffer.megabytes(),
            },
            torrent_cache: torrent_cache.megabytes(),
            up_next_playback: up_next_playback.as_str().to_owned(),
            autoplay: *autoplay,
            arm_enabled: *arm_enabled,
            show_addon_text: *show_addon_text,
            show_cast: *show_cast,
            show_more_like_this: *show_more_like_this,
            featured_catalog: featured_catalog.clone(),
            metadata_source: metadata_source.clone(),
        }
    }

    fn judged(self) -> Result<Preferences, DataFileError> {
        let field = |name: &str| invalid(format!("preferences.{name}"));
        Ok(Preferences::from_stored(
            LanguageList::parse(&self.subtitle_languages)
                .map_err(|_| field("subtitleLanguages"))?,
            LanguageList::parse(&self.audio_languages).map_err(|_| field("audioLanguages"))?,
            SubtitleColor::parse(&self.subtitle_color).map_err(|_| field("subtitleColor"))?,
            SubtitleScale::parse(self.subtitle_scale).map_err(|_| field("subtitleScale"))?,
            StreamBuffer::parse(self.stream_buffer.seconds, self.stream_buffer.megabytes)
                .map_err(|_| field("streamBuffer"))?,
            TorrentCache::parse(self.torrent_cache).map_err(|_| field("torrentCache"))?,
            self.up_next_playback
                .parse::<UpNextPlayback>()
                .map_err(|_| field("upNextPlayback"))?,
            self.autoplay,
            self.arm_enabled,
            self.show_addon_text,
            self.show_cast,
            self.show_more_like_this,
            self.featured_catalog,
            self.metadata_source,
        ))
    }
}

#[derive(Serialize, Deserialize)]
struct FiledAddon {
    url: String,
    manifest: Value,
    enabled: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FiledLink {
    r#type: String,
    source_id: String,
    tmdb_id: u32,
    tmdb_season: Option<u32>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FiledListed {
    id: String,
    name: String,
    has_pin: bool,
    can_manage_addons: bool,
    main: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FiledProfile<'a> {
    id: &'a str,
    preferences: FiledPreferences,
    addons: Vec<FiledAddon>,
    watch_progress: &'a [WatchProgress],
}

/// An extra profile's own key, marked as whose: only a Host that holds no
/// main key writes one.
#[derive(Serialize, Deserialize)]
struct FiledProfileKey {
    profile: String,
    key: String,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FiledCredentials {
    #[serde(skip_serializing_if = "Option::is_none")]
    tmdb_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stremio_auth_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    profile_auth_key: Option<FiledProfileKey>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Written<'a> {
    kind: &'static str,
    format: u32,
    app_version: &'a str,
    exported_at: i64,
    preferences: FiledPreferences,
    /// In the owner's order.
    #[serde(skip_serializing_if = "Option::is_none")]
    addons: Option<Vec<FiledAddon>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    watch_progress: Option<&'a [WatchProgress]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    account: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    account_profiles: Option<Vec<FiledListed>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    profiles: Option<Vec<FiledProfile<'a>>>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    copy: bool,
    title_links: Vec<FiledLink>,
    // The list at the last Addon sync is left out on purpose: it describes this
    // Host's last sync, and on another one would read as removals (ADR-0060).
    #[serde(skip_serializing_if = "Option::is_none")]
    credentials: Option<FiledCredentials>,
}

/// Whose data a file holds.
pub(crate) enum Content<'a> {
    /// One set, naming nobody: it goes into whichever profile is open.
    Open {
        addons: &'a [Addon],
        watch: &'a [WatchProgress],
    },
    Named {
        account: Option<&'a str>,
        listed: &'a [AccountProfile],
        profiles: &'a [ProfileData],
    },
}

/// What a Data file is written from.
pub(crate) struct Holding<'a> {
    pub(crate) app_version: &'a str,
    pub(crate) exported_at: i64,
    /// The device's, and with [`Content::Open`] the profile's too.
    pub(crate) preferences: &'a Preferences,
    pub(crate) content: Content<'a>,
    pub(crate) copy: bool,
    pub(crate) title_links: &'a [TitleLink],
    /// Empty unless the owner asked for them.
    pub(crate) credentials: &'a [(CredentialKind, String)],
}

fn unwritable(detail: &str) -> DataFileError {
    DataFileError::Unwritable {
        detail: detail.to_owned(),
    }
}

fn filed_addons(addons: &[Addon]) -> Result<Vec<FiledAddon>, DataFileError> {
    addons
        .iter()
        .map(|addon| {
            Ok(FiledAddon {
                url: addon.manifest_url().as_str().to_owned(),
                manifest: serde_json::to_value(addon.manifest())
                    .map_err(|_| unwritable("an Addon's manifest has no JSON form"))?,
                enabled: addon.is_enabled(),
            })
        })
        .collect()
}

/// Write the Data file. One the Host would refuse for its size is not written.
pub(crate) fn write(holding: Holding<'_>) -> Result<Exported, DataFileError> {
    let mut credentials = FiledCredentials::default();
    for (kind, value) in holding.credentials {
        let held = Some(value.clone());
        match kind {
            CredentialKind::TmdbKey => credentials.tmdb_key = held,
            CredentialKind::StremioAuthKey => credentials.stremio_auth_key = held,
            CredentialKind::ProfileAuthKey(profile) => {
                credentials.profile_auth_key = Some(FiledProfileKey {
                    profile: profile.as_str().to_owned(),
                    key: value.clone(),
                });
            }
            CredentialKind::TmdbKeyBeforeImport
            | CredentialKind::StremioAuthKeyBeforeImport
            | CredentialKind::ProfileAuthKeyBeforeImport(_) => {}
        }
    }

    let (mut addons, mut watch, mut account, mut listed, mut profiles) =
        (None, None, None, None, None);
    match holding.content {
        Content::Open {
            addons: held,
            watch: seen,
        } => {
            addons = Some(filed_addons(held)?);
            watch = Some(seen);
        }
        Content::Named {
            account: of,
            listed: list,
            profiles: held,
        } => {
            account = of;
            listed = Some(
                list.iter()
                    .map(|profile| FiledListed {
                        id: profile.id.as_str().to_owned(),
                        name: profile.name.clone(),
                        has_pin: profile.has_pin,
                        can_manage_addons: profile.can_manage_addons,
                        main: profile.main,
                    })
                    .collect(),
            );
            profiles = Some(
                held.iter()
                    .map(|data| {
                        Ok(FiledProfile {
                            id: data.profile.as_str(),
                            preferences: FiledPreferences::of(&data.preferences),
                            addons: filed_addons(&data.addons)?,
                            watch_progress: &data.watch,
                        })
                    })
                    .collect::<Result<_, DataFileError>>()?,
            );
        }
    }

    let bytes = serde_json::to_vec_pretty(&Written {
        kind: KIND,
        format: DATA_FILE_FORMAT,
        app_version: holding.app_version,
        exported_at: holding.exported_at,
        preferences: FiledPreferences::of(holding.preferences),
        addons,
        watch_progress: watch,
        account,
        account_profiles: listed,
        profiles,
        copy: holding.copy,
        title_links: holding
            .title_links
            .iter()
            .map(|link| FiledLink {
                r#type: link.r#type.clone(),
                source_id: link.source_id.clone(),
                tmdb_id: link.tmdb_id,
                tmdb_season: link.tmdb_season,
            })
            .collect(),
        credentials: (!holding.credentials.is_empty()).then_some(credentials),
    })
    .map_err(|_| unwritable("it has no JSON form"))?;

    if bytes.len() > MAX_DATA_FILE_BYTES {
        return Err(DataFileError::TooLarge {
            limit: MAX_DATA_FILE_BYTES,
        });
    }
    Ok(Exported(bytes))
}

fn invalid(field: impl Into<String>) -> DataFileError {
    DataFileError::Invalid {
        field: field.into(),
    }
}

/// One part of the document in the shape it should have. What serde says of one
/// that has not is dropped: it quotes values.
fn shaped<T: serde::de::DeserializeOwned>(
    value: Option<Value>,
    field: &str,
) -> Result<T, DataFileError> {
    value
        .and_then(|value| serde_json::from_value(value).ok())
        .ok_or_else(|| invalid(field))
}

/// Whether this is a `{type}/{id}` pair that `T` refuses, rather than something
/// that is not a pair at all.
fn refused_pair<T: TryFrom<UnjudgedPair>>(value: &Value) -> bool {
    UnjudgedPair::deserialize(value)
        .ok()
        .is_some_and(|pair| T::try_from(pair).is_err())
}

/// A list of the document, no longer than `limit`, each item with its name.
fn listed(
    value: Option<Value>,
    field: &str,
    limit: usize,
) -> Result<impl Iterator<Item = (String, Value)>, DataFileError> {
    let field = field.to_owned();
    let items: Vec<Value> = shaped(value, &field)?;
    if items.len() > limit {
        return Err(invalid(field.clone()));
    }
    Ok(items
        .into_iter()
        .enumerate()
        .map(move |(index, item)| (format!("{field}[{index}]"), item)))
}

fn addon(field: &str, item: Value) -> Result<Addon, DataFileError> {
    let filed: FiledAddon = shaped(Some(item), field)?;
    let url = ManifestUrl::parse(&filed.url).map_err(|_| invalid(format!("{field}.url")))?;
    // Through the parse an Addon's own manifest goes through, with its bounds.
    let manifest = Manifest::parse(&filed.manifest.to_string())
        .map_err(|_| invalid(format!("{field}.manifest")))?;
    Ok(Addon::new(url, manifest).with_enabled(filed.enabled))
}

fn entry(field: &str, item: Value) -> Result<WatchProgress, DataFileError> {
    let wrong = |name: &str| invalid(format!("{field}.{name}"));
    // A Title or a Video `parse` refuses fails the whole shape: asked again here
    // so that the refusal still names it.
    let refused_title = item
        .get("title")
        .and_then(|title| TitleCard::deserialize(title).ok())
        .is_some_and(|card| TitleStub::parse(&card).is_err());
    let refused_video = item.get("video").is_some_and(refused_pair::<VideoRef>);
    let filed: WatchProgress = shaped(Some(item), field).map_err(|whole| {
        if refused_title {
            wrong("title")
        } else if refused_video {
            wrong("video")
        } else {
            whole
        }
    })?;
    let below_zero = |seconds: Option<f64>| seconds.is_some_and(|seconds| seconds < 0.0);
    if below_zero(filed.position) {
        return Err(wrong("position"));
    }
    if below_zero(filed.duration) {
        return Err(wrong("duration"));
    }
    if filed
        .binge_group
        .as_ref()
        .is_some_and(|group| group.len() > MAX_STRING_LEN)
    {
        return Err(wrong("bingeGroup"));
    }
    if !(0..=MAX_STAMP).contains(&filed.updated_at) {
        return Err(wrong("updatedAt"));
    }

    Ok(filed)
}

fn title_link(field: &str, item: Value) -> Result<TitleLink, DataFileError> {
    let filed: FiledLink = shaped(Some(item), field)?;
    let named = TitleRef::parse(&filed.r#type, &filed.source_id).map_err(|_| invalid(field))?;
    let tmdb = TmdbId::from_number(filed.tmdb_id).ok_or_else(|| invalid(field))?;
    Ok(TitleLink {
        r#type: named.r#type,
        source_id: named.id,
        tmdb_id: tmdb.0,
        tmdb_season: filed.tmdb_season,
    })
}

fn secret_shaped(value: &str, field: &str) -> Result<(), DataFileError> {
    // Every secret travels in the shape the TMDB key does.
    TmdbKey::parse(value)
        .map(drop)
        .map_err(|_| invalid(format!("credentials.{field}")))
}

fn credentials(value: Option<Value>) -> Result<Vec<(CredentialKind, String)>, DataFileError> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let filed: FiledCredentials = shaped(Some(value), "credentials")?;
    let mut held = Vec::new();
    if let Some(value) = filed.tmdb_key {
        secret_shaped(&value, "tmdbKey")?;
        held.push((CredentialKind::TmdbKey, value));
    }
    if let Some(value) = filed.stremio_auth_key {
        secret_shaped(&value, "stremioAuthKey")?;
        held.push((CredentialKind::StremioAuthKey, value));
    }
    if let Some(extra) = filed.profile_auth_key {
        secret_shaped(&extra.key, "profileAuthKey")?;
        let profile = account_id(&extra.profile, "credentials.profileAuthKey")?;
        held.push((CredentialKind::ProfileAuthKey(profile), extra.key));
    }
    Ok(held)
}

/// An id an Account profile can have.
fn account_id(raw: &str, field: &str) -> Result<ProfileId, DataFileError> {
    ProfileId::parse(raw)
        .filter(|id| !id.is_unowned())
        .ok_or_else(|| invalid(field))
}

fn preferences_of(filed: Option<Value>, field: &str) -> Result<Preferences, DataFileError> {
    // As for a Watch progress entry: a refused Catalog is still named.
    let refused_catalog = filed
        .as_ref()
        .and_then(|filed| filed.pointer("/featuredCatalog/catalog"))
        .is_some_and(refused_pair::<CatalogRef>);
    if refused_catalog {
        return Err(invalid(format!("{field}.featuredCatalog")));
    }
    shaped::<FiledPreferences>(filed, field)?.judged()
}

fn addons_of(value: Option<Value>, field: &str) -> Result<Vec<Addon>, DataFileError> {
    let mut ids: HashSet<AddonId> = HashSet::new();
    listed(value, field, MAX_ITEMS)?
        .map(|(field, item)| {
            let addon = addon(&field, item)?;
            if !ids.insert(addon.id().clone()) {
                return Err(invalid(field));
            }
            Ok(addon)
        })
        .collect()
}

fn watch_of(value: Option<Value>, field: &str) -> Result<Vec<WatchProgress>, DataFileError> {
    listed(value, field, MAX_ENTRIES)?
        .map(|(field, item)| entry(&field, item))
        .collect()
}

fn named(document: &mut serde_json::Map<String, Value>) -> Result<Option<Named>, DataFileError> {
    let Some(filed) = document.remove("profiles") else {
        return Ok(None);
    };
    let account = match document.remove("account") {
        None | Some(Value::Null) => None,
        Some(value) => Some(account_id(
            &shaped::<String>(Some(value), "account")?,
            "account",
        )?),
    };

    let mut ids: HashSet<ProfileId> = HashSet::new();
    let listed_profiles = listed(
        document.remove("accountProfiles"),
        "accountProfiles",
        MAX_PROFILES,
    )?
    .map(|(field, item)| {
        let filed: FiledListed = shaped(Some(item), &field)?;
        let id = account_id(&filed.id, &field)?;
        if !ids.insert(id) || filed.name.len() > MAX_STRING_LEN {
            return Err(invalid(field));
        }
        Ok(AccountProfile {
            id,
            name: filed.name,
            has_pin: filed.has_pin,
            can_manage_addons: filed.can_manage_addons,
            main: filed.main,
            // Not in the file: the next read of the account fills it in.
            picture: None,
        })
    })
    .collect::<Result<Vec<_>, _>>()?;
    // Main is the account, or nothing below can be trusted to say who is.
    let mains: Vec<ProfileId> = listed_profiles
        .iter()
        .filter(|profile| profile.main)
        .map(|profile| profile.id)
        .collect();
    if !listed_profiles.is_empty() && account.map(|account| vec![account]) != Some(mains) {
        return Err(invalid("accountProfiles"));
    }

    let mut ids: HashSet<ProfileId> = HashSet::new();
    let profiles = listed(Some(filed), "profiles", MAX_PROFILES)?
        .map(|(field, mut item)| {
            let mut part = |name: &str| item.as_object_mut().and_then(|held| held.remove(name));
            let id: String = shaped(part("id"), &format!("{field}.id"))?;
            let profile = ProfileId::parse(&id).ok_or_else(|| invalid(format!("{field}.id")))?;
            if !ids.insert(profile) {
                return Err(invalid(field.clone()));
            }
            Ok(ProfileData {
                profile,
                preferences: preferences_of(part("preferences"), &format!("{field}.preferences"))?,
                addons: addons_of(part("addons"), &format!("{field}.addons"))?,
                watch: watch_of(part("watchProgress"), &format!("{field}.watchProgress"))?,
            })
        })
        .collect::<Result<_, _>>()?;

    Ok(Some(Named {
        account,
        listed: listed_profiles,
        profiles,
    }))
}

/// A key has to say whose it is wherever the file names profiles.
fn keys_fit(
    named: Option<&Named>,
    credentials: &[(CredentialKind, String)],
) -> Result<(), DataFileError> {
    let mut main = false;
    let mut extra = None;
    for (kind, _) in credentials {
        match kind {
            CredentialKind::StremioAuthKey => main = true,
            CredentialKind::ProfileAuthKey(profile) => extra = Some(*profile),
            _ => {}
        }
    }
    let fits = match (named, extra) {
        (Some(named), None) => !main || (named.account.is_some() && !named.listed.is_empty()),
        (Some(named), Some(extra)) => {
            !main
                && named
                    .listed
                    .iter()
                    .any(|profile| profile.id == extra && !profile.main)
        }
        (None, extra) => extra.is_none(),
    };
    match fits {
        true => Ok(()),
        false => Err(invalid("credentials")),
    }
}

impl DataFile {
    /// Judge a file whole: it is usable, or why not.
    pub fn parse(bytes: &[u8]) -> Result<Self, DataFileError> {
        if bytes.len() > MAX_DATA_FILE_BYTES {
            return Err(DataFileError::TooLarge {
                limit: MAX_DATA_FILE_BYTES,
            });
        }
        let Ok(Value::Object(mut document)) = serde_json::from_slice(bytes) else {
            return Err(DataFileError::NotOurs);
        };
        if document.get("kind").and_then(Value::as_str) != Some(KIND) {
            return Err(DataFileError::NotOurs);
        }
        // The format first: a newer file may spell everything else differently.
        let format: u64 = shaped(document.remove("format"), "format")?;
        if format > u64::from(DATA_FILE_FORMAT) {
            return Err(DataFileError::NewerFormat {
                format,
                supported: DATA_FILE_FORMAT,
            });
        }
        if format == 0 {
            return Err(invalid("format"));
        }

        let app_version: String = shaped(document.remove("appVersion"), "appVersion")?;
        if app_version.len() > 64 {
            return Err(invalid("appVersion"));
        }
        let exported_at: i64 = shaped(document.remove("exportedAt"), "exportedAt")?;
        let preferences = preferences_of(document.remove("preferences"), "preferences")?;

        // A file of the first format is read as it always was.
        let format = format as u32;
        let named = match format {
            1 => None,
            _ => named(&mut document)?,
        };
        let copy = format > 1 && document.get("copy").and_then(Value::as_bool) == Some(true);
        let (addons, watch) = match &named {
            Some(_) => (Vec::new(), Vec::new()),
            None => (
                addons_of(document.remove("addons"), "addons")?,
                watch_of(document.remove("watchProgress"), "watchProgress")?,
            ),
        };
        let title_links = listed(document.remove("titleLinks"), "titleLinks", MAX_ENTRIES)?
            .map(|(field, item)| title_link(&field, item))
            .collect::<Result<_, _>>()?;
        let credentials = credentials(document.remove("credentials"))?;
        keys_fit(named.as_ref(), &credentials)?;

        Ok(Self {
            format,
            app_version,
            exported_at,
            preferences,
            addons,
            watch,
            title_links,
            credentials,
            named,
            copy,
        })
    }

    /// Whether it brings a Stremio key, main's or an extra's.
    pub(crate) fn signs_in(&self) -> bool {
        self.credentials.iter().any(|(kind, _)| {
            matches!(
                kind,
                CredentialKind::StremioAuthKey | CredentialKind::ProfileAuthKey(_)
            )
        })
    }

    pub fn summary(&self) -> DataSummary {
        let entries = self.named.as_ref().map(|named| named.profiles.as_slice());
        let counted = |own: usize, of: fn(&ProfileData) -> usize| {
            entries.map_or(own, |held| held.iter().map(of).sum())
        };
        DataSummary {
            format: self.format,
            app_version: self.app_version.clone(),
            exported_at: self.exported_at,
            addons: counted(self.addons.len(), |data| data.addons.len()),
            videos: counted(self.watch.len(), |data| data.watch.len()),
            tmdb_key: self
                .credentials
                .iter()
                .any(|(kind, _)| *kind == CredentialKind::TmdbKey),
            stremio_sign_in: self.signs_in(),
            profiles: self.named.as_ref().map(|named| {
                named
                    .profiles
                    .iter()
                    .filter_map(|data| {
                        let listed = named.listed.iter().find(|held| held.id == data.profile);
                        listed.map(|held| held.name.clone())
                    })
                    .collect()
            }),
            copy: self.copy,
        }
    }
}

fn video_key(video: &VideoRef) -> (&str, &str) {
    (&video.r#type, &video.id)
}

/// The imported entries that win over what is held: a Video not held, or a
/// later write of one that is. A tie keeps the held one.
pub(crate) fn newer_watch(
    held: &[WatchProgress],
    imported: &[WatchProgress],
) -> Vec<WatchProgress> {
    let held: HashMap<_, _> = held
        .iter()
        .map(|entry| (video_key(&entry.video), entry.updated_at))
        .collect();
    let mut winners: HashMap<(&str, &str), &WatchProgress> = HashMap::new();
    for entry in imported {
        let key = video_key(&entry.video);
        let beats_held = held.get(&key).is_none_or(|at| entry.updated_at > *at);
        let beats_file = winners
            .get(&key)
            .is_none_or(|other| entry.updated_at > other.updated_at);
        if beats_held && beats_file {
            winners.insert(key, entry);
        }
    }

    let mut winners: Vec<WatchProgress> = winners.into_values().cloned().collect();
    winners.sort_by(|a, b| {
        (b.updated_at, video_key(&a.video)).cmp(&(a.updated_at, video_key(&b.video)))
    });
    winners
}

/// The imported links for ids nothing is held for: added, never overwritten.
pub(crate) fn new_links(held: &[TitleLink], imported: &[TitleLink]) -> Vec<TitleLink> {
    let mut known: HashSet<(&str, &str)> = held
        .iter()
        .map(|link| (link.r#type.as_str(), link.source_id.as_str()))
        .collect();
    imported
        .iter()
        .filter(|link| known.insert((&link.r#type, &link.source_id)))
        .cloned()
        .collect()
}
