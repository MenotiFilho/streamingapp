//! The real HTTP client for Stremio's account service (#30).
//!
//! Stremio's API is JSON over POST, reached at `https://api.strem.io/api`.
//! This implements [`host_core::StremioApi`] using `ureq`, with the same
//! native TLS and platform certificates as [`crate::HttpFetcher`].

use host_core::{
    AccountUser, CodeRead, LibraryMeta, ListedProfile, Pin, ProfileAuthError, ProfileId,
    ProfileList, ProfileSession, SignInCode, StremioApi, SyncError,
};
use serde_json::Value;

use crate::{default_agent, MAX_BODY_BYTES};

const DEFAULT_ENDPOINT: &str = "https://api.strem.io/api";

/// A profile's `avatar` is which of Stremio's twelve pictures it has, as
/// stremio-web reads it (`useAvatar.ts`). Each client loads it from there.
const AVATARS: &str = "https://www.stremio.com/images/avatars/avatar-";

/// Where a sign-in code is created and read (ADR-0059 §1).
const DEFAULT_LINK_ENDPOINT: &str = "https://link.stremio.com/api/v2";

/// What the read of a code answers until it is approved, and once it is dead.
const NOT_APPROVED: i64 = 101;

/// The real Stremio account client, over HTTP.
pub struct HttpStremio {
    agent: ureq::Agent,
    endpoint: String,
    link_endpoint: String,
}

impl HttpStremio {
    pub fn new() -> Self {
        Self {
            agent: default_agent(),
            endpoint: DEFAULT_ENDPOINT.to_owned(),
            link_endpoint: DEFAULT_LINK_ENDPOINT.to_owned(),
        }
    }

    /// Point at a different endpoint, for tests.
    pub fn with_endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.endpoint = endpoint.into();
        self
    }

    /// Point sign-in by code elsewhere, for tests.
    pub fn with_link_endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.link_endpoint = endpoint.into();
        self
    }

    /// A GET on the link service. A code travels in the query, so no error here
    /// quotes the transport's own words, which may carry the URL.
    fn get_link(&self, path_and_query: &str) -> Result<Value, SyncError> {
        let url = format!(
            "{}/{path_and_query}",
            self.link_endpoint.trim_end_matches('/')
        );
        let response = self.agent.get(&url).call().map_err(|error| match error {
            ureq::Error::StatusCode(code) => SyncError::Refused {
                detail: format!("Stremio answered with status {code}"),
            },
            _ => SyncError::Unreachable {
                detail: "the sign-in service did not answer".to_owned(),
            },
        })?;
        let unreadable = || SyncError::Malformed {
            detail: "the sign-in service's answer could not be read".to_owned(),
        };
        let text = response
            .into_body()
            .into_with_config()
            .limit(MAX_BODY_BYTES)
            .read_to_string()
            .map_err(|_| unreadable())?;
        serde_json::from_str(&text).map_err(|_| unreadable())
    }

    /// The request of the two profile calls. Unlike `post` it keeps nothing
    /// Stremio wrote of a refusal, which might repeat the key or the PIN, and
    /// takes a server in trouble, or a cut-off answer, for no answer at all.
    fn profile_call(&self, action: &str, body: &Value) -> Result<Vec<u8>, ProfileAuthError> {
        let url = format!("{}/{action}", self.endpoint.trim_end_matches('/'));
        let failed = |error| match error {
            ureq::Error::StatusCode(408 | 429 | 500..) => ProfileAuthError::Unreachable,
            ureq::Error::StatusCode(_) | ureq::Error::BodyExceedsLimit(_) => {
                ProfileAuthError::Refused
            }
            _ => ProfileAuthError::Unreachable,
        };
        self.agent
            .post(&url)
            .header("Content-Type", "application/json")
            .send(body.to_string().as_str())
            .map_err(failed)?
            .into_body()
            .into_with_config()
            .limit(MAX_BODY_BYTES)
            .read_to_vec()
            .map_err(failed)
    }

    fn post(&self, action: &str, body: &Value) -> Result<Value, SyncError> {
        let url = format!("{}/{}", self.endpoint.trim_end_matches('/'), action);
        let payload = serde_json::to_string(body).map_err(|error| SyncError::Malformed {
            detail: error.to_string(),
        })?;

        let response = self
            .agent
            .post(&url)
            .header("Content-Type", "application/json")
            .send(payload.as_str())
            .map_err(|error| match error {
                ureq::Error::StatusCode(code) => SyncError::Refused {
                    detail: format!("Stremio answered with status {code}"),
                },
                other => SyncError::Unreachable {
                    detail: other.to_string(),
                },
            })?;

        let text = response
            .into_body()
            .into_with_config()
            .limit(MAX_BODY_BYTES)
            .read_to_string()
            .map_err(|error| SyncError::Malformed {
                detail: error.to_string(),
            })?;

        let value: Value = serde_json::from_str(&text).map_err(|error| SyncError::Malformed {
            detail: error.to_string(),
        })?;

        if let Some(err) = value.get("error") {
            let message = err
                .get("message")
                .and_then(Value::as_str)
                .or_else(|| err.as_str())
                .unwrap_or("unknown error");
            return Err(SyncError::Refused {
                detail: message.to_owned(),
            });
        }

        Ok(value)
    }
}

impl Default for HttpStremio {
    fn default() -> Self {
        Self::new()
    }
}

/// Read `create`'s answer. Its QR image is not used: a client draws its own.
fn sign_in_code_from(value: &Value) -> Result<SignInCode, SyncError> {
    let field = |name: &str| {
        value
            .get("result")
            .and_then(|result| result.get(name))
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| SyncError::Malformed {
                detail: format!("the sign-in service's answer carries no {name}"),
            })
    };
    Ok(SignInCode {
        code: field("code")?,
        link: field("link")?,
    })
}

/// Read `read`'s answer.
fn code_read_from(value: &Value) -> Result<CodeRead, SyncError> {
    if let Some(error) = value.get("error").filter(|error| !error.is_null()) {
        return match error.get("code").and_then(Value::as_i64) {
            Some(NOT_APPROVED) => Ok(CodeRead::NotYet),
            _ => Err(SyncError::Refused {
                detail: "the sign-in service refused the read".to_owned(),
            }),
        };
    }
    value
        .get("result")
        .and_then(|result| result.get("authKey"))
        .and_then(Value::as_str)
        .filter(|key| !key.is_empty())
        .map(|key| CodeRead::Approved(key.to_owned()))
        .ok_or_else(|| SyncError::Malformed {
            detail: "the sign-in service's answer carries no authKey".to_owned(),
        })
}

/// Read `datastoreMeta`'s `[[id, mtime], …]` answer.
fn library_meta_from(value: &Value) -> Result<Vec<LibraryMeta>, SyncError> {
    let result = value.get("result").ok_or_else(|| SyncError::Malformed {
        detail: "datastoreMeta response carries no result".to_owned(),
    })?;
    let pairs = result.as_array().ok_or_else(|| SyncError::Malformed {
        detail: "datastoreMeta result is not an array".to_owned(),
    })?;

    pairs
        .iter()
        .map(|pair| {
            let pair = pair.as_array().ok_or_else(|| SyncError::Malformed {
                detail: "a datastoreMeta entry is not an [id, mtime] pair".to_owned(),
            })?;
            let id = pair
                .first()
                .and_then(Value::as_str)
                .filter(|id| !id.is_empty())
                .ok_or_else(|| SyncError::Malformed {
                    detail: "a datastoreMeta entry has no id".to_owned(),
                })?;
            let mtime =
                pair.get(1)
                    .and_then(Value::as_i64)
                    .ok_or_else(|| SyncError::Malformed {
                        detail: "a datastoreMeta entry has no numeric mtime".to_owned(),
                    })?;
            Ok(LibraryMeta {
                id: id.to_owned(),
                mtime,
            })
        })
        .collect()
}

/// What Stremio calls a main profile nobody has named.
const UNNAMED_PROFILE: &str = "Master Profile";

/// Read the profiles off `getUser`'s answer. An odd shape is no list at all: a
/// shorter one would hide somebody.
fn profiles_from(value: &Value) -> Result<ProfileList, SyncError> {
    let unreadable = || SyncError::Malformed {
        detail: "getUser answered an unreadable profile list".to_owned(),
    };
    let user = &value["result"];
    let id = |text: &str| ProfileId::parse(text).ok_or_else(unreadable);
    let key_of = id(user["_id"].as_str().ok_or_else(unreadable)?)?;
    let main = match &user["parent_id"] {
        Value::Null => key_of,
        Value::String(parent) if parent.is_empty() => key_of,
        Value::String(parent) => id(parent)?,
        _ => return Err(unreadable()),
    };
    let held = match &user["premiumPrefs"] {
        Value::Null => &Value::Null,
        Value::Object(prefs) => prefs.get("userProfiles").unwrap_or(&Value::Null),
        _ => return Err(unreadable()),
    };
    let profiles = match held {
        Value::Null => Vec::new(),
        Value::Object(entries) => entries
            .iter()
            .map(|(key, entry)| {
                let entry = entry.as_object().ok_or_else(unreadable)?;
                let field = |name: &str| entry.get(name).filter(|value| !value.is_null());
                Ok(ListedProfile {
                    id: id(key)?,
                    name: field("name")
                        .and_then(Value::as_str)
                        .filter(|name| !name.is_empty() && *name != UNNAMED_PROFILE)
                        .map(str::to_owned),
                    has_pin: field("hasPin").and_then(Value::as_bool),
                    // Said, but not as a yes or a no, permits nothing.
                    can_manage_addons: field("canManageAddons")
                        .map(|flag| flag.as_bool().unwrap_or(false)),
                    picture: field("avatar")
                        .and_then(Value::as_u64)
                        .filter(|number| *number < 12)
                        .map(|number| format!("{AVATARS}{number}.png")),
                })
            })
            .collect::<Result<_, SyncError>>()?,
        _ => return Err(unreadable()),
    };
    let account_avatar = user["avatar"]
        .as_str()
        .filter(|text| key_of == main && !text.is_empty())
        .map(str::to_owned);
    Ok(ProfileList {
        main,
        key_of,
        account_avatar,
        profiles,
    })
}

/// Read `authenticateProfile`'s answer: the key and user of the profile asked
/// for, or a refusal. Nothing of what Stremio wrote is kept of one.
fn session_from(body: &[u8], asked: ProfileId) -> Option<ProfileSession> {
    let value: Value = serde_json::from_slice(body).ok()?;
    if !value["error"].is_null() {
        return None;
    }
    let auth_key = value["result"]["authKey"]
        .as_str()
        .filter(|key| !key.is_empty())?;
    let user = &value["result"]["user"];
    let id = user["_id"].as_str().filter(|id| *id == asked.as_str())?;
    // Only who it is decides entry. The rest is read as the list reads it, so
    // that an odd word never passes for a wrong PIN.
    let flag = &user["premiumPrefs"]["userProfiles"][id]["canManageAddons"];
    let can_manage_addons = flag.is_null() || flag.as_bool() == Some(true);
    Some(ProfileSession {
        auth_key: auth_key.to_owned(),
        user: described(user, id, can_manage_addons),
    })
}

/// Read `getUser`'s answer: the `_id`, and
/// `premiumPrefs.userProfiles[<_id>].canManageAddons`, true when absent, as
/// stremio-core reads it. Anything of another shape is no answer.
fn user_from(value: &Value) -> Result<AccountUser, SyncError> {
    let unreadable = || SyncError::Malformed {
        detail: "getUser answered something unreadable".to_owned(),
    };
    // `null` and absent are the same to the account; any other non-object is not.
    fn within<'a>(value: &'a Value, key: &str) -> Result<Option<&'a Value>, ()> {
        match value.as_object().ok_or(())?.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(inner) => Ok(Some(inner)),
        }
    }
    let user = &value["result"];
    let id = user["_id"]
        .as_str()
        .filter(|id| !id.is_empty())
        .ok_or_else(unreadable)?;
    let flag = within(user, "premiumPrefs")
        .and_then(|prefs| prefs.map_or(Ok(None), |prefs| within(prefs, "userProfiles")))
        .and_then(|profiles| profiles.map_or(Ok(None), |profiles| within(profiles, id)))
        .and_then(|profile| profile.map_or(Ok(None), |profile| within(profile, "canManageAddons")))
        .map_err(|()| unreadable())?;
    let can_manage_addons = match flag {
        None => true,
        Some(flag) => flag.as_bool().ok_or_else(unreadable)?,
    };
    Ok(described(user, id, can_manage_addons))
}

/// The rest of a user. Shown in Settings only: anything odd is absent, so that
/// it never stops the Addon sync, which needs the two given here.
fn described(user: &Value, id: &str, can_manage_addons: bool) -> AccountUser {
    let own = &user["premiumPrefs"]["userProfiles"][id];
    let text = |value: &Value| {
        value
            .as_str()
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    AccountUser {
        id: id.to_owned(),
        can_manage_addons,
        email: text(&user["email"]),
        avatar: text(&user["avatar"]).or_else(|| text(&own["gravatar"])),
        profile_name: text(&own["name"]).filter(|name| name != UNNAMED_PROFILE),
        additional_profile: text(&user["parent_id"]).is_some(),
        main_id: text(&user["parent_id"]),
    }
}

/// Read `addonCollectionGet`'s `{addons, lastModified}` answer. An answer with no
/// list is not an empty one.
fn addons_from(value: &Value) -> Result<Vec<Value>, SyncError> {
    value["result"]["addons"]
        .as_array()
        .cloned()
        .ok_or_else(|| SyncError::Malformed {
            detail: "addonCollectionGet response carries no list".to_owned(),
        })
}

/// Stremio's message may quote what was sent, and the list holds addresses.
fn without_addresses(error: SyncError) -> SyncError {
    match error {
        SyncError::Refused { detail } if detail.contains("://") => SyncError::Refused {
            detail: "Stremio refused the Addon list".to_owned(),
        },
        other => other,
    }
}

impl StremioApi for HttpStremio {
    fn login(&self, email: &str, password: &str) -> Result<String, SyncError> {
        let body = serde_json::json!({
            "type": "Login",
            "email": email,
            "password": password,
            "facebook": false,
        });

        let value = self.post("login", &body)?;
        let key = value
            .get("result")
            .and_then(|res| res.get("authKey").or_else(|| res.get("key")))
            .or_else(|| value.get("authKey"))
            .and_then(Value::as_str)
            .ok_or_else(|| SyncError::Malformed {
                detail: "login response carries no authKey".to_owned(),
            })?;

        Ok(key.to_owned())
    }

    fn library(&self, auth_key: &str, ids: Option<&[String]>) -> Result<Vec<Value>, SyncError> {
        let body = match ids {
            Some(ids) => serde_json::json!({
                "authKey": auth_key,
                "collection": "libraryItem",
                "all": false,
                "ids": ids,
            }),
            None => serde_json::json!({
                "authKey": auth_key,
                "collection": "libraryItem",
                "all": true,
            }),
        };

        let value = self.post("datastoreGet", &body)?;
        let result = value.get("result").ok_or_else(|| SyncError::Malformed {
            detail: "datastoreGet response carries no result".to_owned(),
        })?;

        let items = result.as_array().ok_or_else(|| SyncError::Malformed {
            detail: "datastoreGet result is not an array".to_owned(),
        })?;

        Ok(items.clone())
    }

    fn library_meta(&self, auth_key: &str) -> Result<Vec<LibraryMeta>, SyncError> {
        let body = serde_json::json!({
            "authKey": auth_key,
            "collection": "libraryItem",
        });

        let value = self.post("datastoreMeta", &body)?;
        library_meta_from(&value)
    }

    fn put_library(&self, auth_key: &str, items: &[Value]) -> Result<(), SyncError> {
        let body = serde_json::json!({
            "authKey": auth_key,
            "collection": "libraryItem",
            "changes": items,
        });

        let _ = self.post("datastorePut", &body)?;
        Ok(())
    }

    fn create_code(&self) -> Result<SignInCode, SyncError> {
        sign_in_code_from(&self.get_link("create?type=Create")?)
    }

    fn read_code(&self, code: &str) -> Result<CodeRead, SyncError> {
        // A code is letters and digits; anything else would rewrite the query.
        if !code.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(SyncError::Malformed {
                detail: "that is not a sign-in code".to_owned(),
            });
        }
        code_read_from(&self.get_link(&format!("read?type=Read&code={code}"))?)
    }

    fn user(&self, auth_key: &str) -> Result<AccountUser, SyncError> {
        let body = serde_json::json!({ "type": "GetUser", "authKey": auth_key });
        user_from(&self.post("getUser", &body)?)
    }

    fn addon_collection(&self, auth_key: &str) -> Result<Vec<Value>, SyncError> {
        let body = serde_json::json!({
            "type": "AddonCollectionGet",
            "authKey": auth_key,
            "update": true,
        });

        let value = self
            .post("addonCollectionGet", &body)
            .map_err(without_addresses)?;
        addons_from(&value)
    }

    fn set_addon_collection(&self, auth_key: &str, entries: &[Value]) -> Result<(), SyncError> {
        let body = serde_json::json!({
            "type": "AddonCollectionSet",
            "authKey": auth_key,
            "addons": entries,
        });

        let value = self
            .post("addonCollectionSet", &body)
            .map_err(without_addresses)?;
        // Only a plain yes: a list taken for written would be remembered as synced.
        if value["result"]["success"].as_bool() != Some(true) {
            return Err(SyncError::Malformed {
                detail: "addonCollectionSet did not say it succeeded".to_owned(),
            });
        }
        Ok(())
    }

    fn profiles(&self, auth_key: &str) -> Result<ProfileList, SyncError> {
        let body = serde_json::json!({ "type": "GetUser", "authKey": auth_key });
        let refused = || SyncError::Refused {
            detail: "the profile list was refused".to_owned(),
        };
        let answer = self
            .profile_call("getUser", &body)
            .map_err(|error| match error {
                ProfileAuthError::Refused => refused(),
                ProfileAuthError::Unreachable => SyncError::Unreachable {
                    detail: "the profile list did not arrive".to_owned(),
                },
            })?;
        let value: Value = serde_json::from_slice(&answer).map_err(|_| SyncError::Malformed {
            detail: "getUser answered something unreadable".to_owned(),
        })?;
        if !value["error"].is_null() {
            return Err(refused());
        }
        profiles_from(&value)
    }

    fn authenticate_profile(
        &self,
        main_key: &str,
        profile_id: ProfileId,
        pin: Option<&Pin>,
    ) -> Result<ProfileSession, ProfileAuthError> {
        let body = serde_json::json!({
            "type": "AuthenticateProfile",
            "authKey": main_key,
            "profileId": profile_id.as_str(),
            "pin": pin.map_or("", Pin::expose),
        });
        let answer = self.profile_call("premiumPrefs/authenticateProfile", &body)?;

        session_from(&answer, profile_id).ok_or(ProfileAuthError::Refused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    #[test]
    fn http_stremio_defaults_to_stremio_api_url() {
        let client = HttpStremio::new();
        assert_eq!(client.endpoint, DEFAULT_ENDPOINT);
    }

    #[test]
    fn datastore_meta_reads_id_mtime_pairs() {
        assert_eq!(
            library_meta_from(&serde_json::json!({
                "result": [["tt0903747", 1_793_227_810_000_i64], ["tt0133093", 1_793_227_800_000_i64]]
            }))
            .expect("a well-formed index"),
            vec![
                LibraryMeta {
                    id: "tt0903747".to_owned(),
                    mtime: 1_793_227_810_000,
                },
                LibraryMeta {
                    id: "tt0133093".to_owned(),
                    mtime: 1_793_227_800_000,
                },
            ]
        );
    }

    #[test]
    fn a_malformed_index_is_a_malformed_answer() {
        assert!(matches!(
            library_meta_from(&serde_json::json!({"result": [["only-an-id"]]})),
            Err(SyncError::Malformed { .. })
        ));
        assert!(matches!(
            library_meta_from(&serde_json::json!({})),
            Err(SyncError::Malformed { .. })
        ));
    }

    #[test]
    fn a_created_code_is_read_and_the_image_is_left() {
        let value = serde_json::json!({"result": {
            "code": "AB12",
            "link": "https://link.example.org/AB12",
            "qrcode": "https://link.example.org/AB12.png"
        }});

        let code = sign_in_code_from(&value).expect("a code");
        assert_eq!(code.code, "AB12");
        assert_eq!(code.link, "https://link.example.org/AB12");
        assert!(matches!(
            sign_in_code_from(&serde_json::json!({"result": {"code": "AB12"}})),
            Err(SyncError::Malformed { .. })
        ));
    }

    #[test]
    fn an_approved_read_carries_the_key_and_the_dead_code_answer_is_not_yet() {
        assert_eq!(
            code_read_from(&serde_json::json!({"result": {"authKey": "KEY", "user": {}}})),
            Ok(CodeRead::Approved("KEY".to_owned()))
        );
        assert_eq!(
            code_read_from(&serde_json::json!({
                "error": {"message": "Invalid or expired token", "code": 101}
            })),
            Ok(CodeRead::NotYet)
        );
        assert!(matches!(
            code_read_from(&serde_json::json!({"error": {"message": "other", "code": 1}})),
            Err(SyncError::Refused { .. })
        ));
        assert!(matches!(
            code_read_from(&serde_json::json!({"result": {}})),
            Err(SyncError::Malformed { .. })
        ));
    }

    /// A server on this machine that answers one request and says what it was.
    fn answering(body: &'static str) -> (String, std::thread::JoinHandle<String>) {
        answering_status("200 OK", body)
    }

    fn answering_status(
        status: &'static str,
        body: &'static str,
    ) -> (String, std::thread::JoinHandle<String>) {
        use std::io::{Read, Write};

        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a free port");
        let endpoint = format!("http://{}", listener.local_addr().expect("an address"));
        let served = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("a request");
            let mut request = Vec::new();
            let mut chunk = [0; 1024];
            // Headers and body may arrive apart.
            loop {
                let read = stream.read(&mut chunk).expect("readable");
                request.extend_from_slice(&chunk[..read]);
                let text = String::from_utf8_lossy(&request);
                let whole = text.split_once("\r\n\r\n").is_some_and(|(head, sent)| {
                    let length = head.lines().find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        name.eq_ignore_ascii_case("content-length")
                            .then(|| value.trim().parse::<usize>().ok())?
                    });
                    sent.len() >= length.unwrap_or(0)
                });
                if whole || read == 0 {
                    break;
                }
            }
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .expect("writable");
            String::from_utf8_lossy(&request).into_owned()
        });
        (endpoint, served)
    }

    const PROFILE: &str = "bbbbbbbbbbbbbbbbbbbbbbbb";
    const MAIN: &str = "aaaaaaaaaaaaaaaaaaaaaaaa";
    const EXTRA: &str = r#"{"result":{"authKey":"PROFILEKEY","user":{
        "_id":"bbbbbbbbbbbbbbbbbbbbbbbb","parent_id":"aaaaaaaaaaaaaaaaaaaaaaaa"}}}"#;

    fn profile() -> ProfileId {
        ProfileId::parse(PROFILE).expect("an id")
    }

    fn enter(endpoint: String, pin: Option<&Pin>) -> Result<ProfileSession, ProfileAuthError> {
        HttpStremio::new()
            .with_endpoint(endpoint)
            .authenticate_profile("MAINKEY", profile(), pin)
    }

    #[test]
    fn a_profile_is_entered_with_the_main_key_its_id_and_its_pin() {
        for (pin, sent) in [(Some(Pin::new("7391")), "7391"), (None, "")] {
            let (endpoint, served) = answering(EXTRA);

            let session = enter(endpoint, pin.as_ref()).expect("let in");

            assert_eq!(session.auth_key, "PROFILEKEY");
            assert_eq!(session.user.id, PROFILE);
            assert!(session.user.additional_profile);
            let request = served.join().expect("served");
            assert!(
                request.starts_with("POST /premiumPrefs/authenticateProfile "),
                "{request}"
            );
            let (_, body) = request.split_once("\r\n\r\n").expect("a body");
            assert_eq!(
                serde_json::from_str::<Value>(body).expect("JSON"),
                serde_json::json!({
                    "type": "AuthenticateProfile",
                    "authKey": "MAINKEY",
                    "profileId": PROFILE,
                    "pin": sent,
                })
            );
        }
    }

    #[test]
    fn any_answer_but_the_profiles_key_and_user_is_one_plain_refusal() {
        for (status, body) in [
            (
                "200 OK",
                r#"{"error":{"message":"wrong pin 7391 for MAINKEY","code":1}}"#,
            ),
            ("200 OK", r#"{"error":"Session does not exist"}"#),
            ("403 Forbidden", r#"{"error":"no"}"#),
            ("401 Unauthorized", ""),
            ("200 OK", "<html>"),
            ("200 OK", "{}"),
            ("200 OK", r#"{"result":{"authKey":"PROFILEKEY"}}"#),
            (
                "200 OK",
                r#"{"result":{"authKey":"","user":{"_id":"bbbbbbbbbbbbbbbbbbbbbbbb"}}}"#,
            ),
            // Somebody else than the profile asked for.
            (
                "200 OK",
                r#"{"result":{"authKey":"PROFILEKEY","user":{"_id":"cccc"}}}"#,
            ),
        ] {
            let (endpoint, served) = answering_status(status, body);

            let refused = enter(endpoint, Some(&Pin::new("7391")));

            assert_eq!(refused, Err(ProfileAuthError::Refused), "{status} {body}");
            served.join().expect("served");
        }
    }

    #[test]
    fn a_server_in_trouble_is_unreachable_and_not_a_refusal() {
        for status in [
            "408 Request Timeout",
            "429 Too Many Requests",
            "500 Internal Server Error",
            "503 Service Unavailable",
        ] {
            let (endpoint, served) = answering_status(status, r#"{"error":"busy"}"#);
            assert_eq!(
                enter(endpoint, None),
                Err(ProfileAuthError::Unreachable),
                "{status}"
            );
            served.join().expect("served");

            let (endpoint, served) = answering_status(status, "");
            let list = HttpStremio::new()
                .with_endpoint(endpoint)
                .profiles("MAINKEY");
            assert!(
                matches!(list, Err(SyncError::Unreachable { .. })),
                "{status}: {list:?}"
            );
            served.join().expect("served");
        }
    }

    #[test]
    fn a_refused_list_repeats_nothing_stremio_said() {
        for (status, body) in [
            ("200 OK", r#"{"error":{"message":"no session MAINKEY"}}"#),
            ("200 OK", r#"{"error":"MAINKEY"}"#),
            ("403 Forbidden", "MAINKEY"),
        ] {
            let (endpoint, served) = answering_status(status, body);

            let refused = HttpStremio::new()
                .with_endpoint(endpoint)
                .profiles("MAINKEY")
                .expect_err("refused");

            assert!(matches!(refused, SyncError::Refused { .. }), "{refused:?}");
            assert!(!format!("{refused} {refused:?}").contains("MAINKEY"));
            served.join().expect("served");
        }
    }

    /// Answers every request with a redirect to `location`, and counts the
    /// requests that carried a PIN.
    fn redirecting(status: &'static str, location: Option<String>) -> (String, Arc<AtomicUsize>) {
        use std::io::{Read, Write};

        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a free port");
        let endpoint = format!("http://{}", listener.local_addr().expect("an address"));
        let location = location.unwrap_or_else(|| format!("{endpoint}/again"));
        let pins = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&pins);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.expect("a request");
                let mut request = Vec::new();
                let mut chunk = [0; 1024];
                stream
                    .set_read_timeout(Some(std::time::Duration::from_millis(200)))
                    .expect("a timeout");
                while let Ok(read @ 1..) = stream.read(&mut chunk) {
                    request.extend_from_slice(&chunk[..read]);
                }
                if String::from_utf8_lossy(&request).contains("7391") {
                    seen.fetch_add(1, Ordering::SeqCst);
                }
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
            }
        });
        (endpoint, pins)
    }

    #[test]
    fn a_redirect_never_sends_the_pin_again() {
        for status in ["307 Temporary Redirect", "308 Permanent Redirect"] {
            let (target, reached) = redirecting("200 OK", Some(String::new()));
            let (endpoint, first) = redirecting(status, Some(target));

            let answer = enter(endpoint, Some(&Pin::new("7391")));

            assert_eq!(answer, Err(ProfileAuthError::Unreachable), "{status}");
            assert_eq!(first.load(Ordering::SeqCst), 1);
            assert_eq!(reached.load(Ordering::SeqCst), 0, "{status}");
        }
    }

    #[test]
    fn redirects_without_end_are_unreachable() {
        let (endpoint, pins) = redirecting("302 Found", None);

        let answer = enter(endpoint, Some(&Pin::new("7391")));

        assert_eq!(answer, Err(ProfileAuthError::Unreachable));
        assert_eq!(pins.load(Ordering::SeqCst), 1, "only the first carries it");
    }

    #[test]
    fn an_odd_optional_word_about_the_profile_does_not_stop_it_being_entered() {
        for prefs in [
            serde_json::json!({"userProfiles": {PROFILE: {"canManageAddons": 1}}}),
            serde_json::json!({"userProfiles": {PROFILE: {"canManageAddons": "true"}}}),
            serde_json::json!({"userProfiles": []}),
            serde_json::json!("x"),
        ] {
            let body = serde_json::json!({"result": {
                "authKey": "PROFILEKEY",
                "user": {"_id": PROFILE, "parent_id": MAIN, "premiumPrefs": prefs}
            }});

            let session = session_from(body.to_string().as_bytes(), profile())
                .unwrap_or_else(|| panic!("let in: {prefs}"));

            let odd_flag = prefs["userProfiles"][PROFILE]["canManageAddons"] != Value::Null;
            assert_eq!(session.user.can_manage_addons, !odd_flag, "{prefs}");
        }
    }

    #[test]
    fn nothing_answering_is_unreachable_and_not_a_refusal() {
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|listener| listener.local_addr())
            .expect("a port")
            .port();
        let endpoint = format!("http://127.0.0.1:{port}");

        assert_eq!(
            enter(endpoint.clone(), None),
            Err(ProfileAuthError::Unreachable)
        );
        assert!(matches!(
            HttpStremio::new()
                .with_endpoint(endpoint)
                .profiles("MAINKEY"),
            Err(SyncError::Unreachable { .. })
        ));
    }

    #[test]
    fn a_session_says_neither_its_key_nor_the_pin() {
        let (endpoint, served) = answering(EXTRA);
        let session = enter(endpoint, Some(&Pin::new("7391"))).expect("let in");
        served.join().expect("served");

        let said = format!("{session:?}");

        assert!(
            !said.contains("PROFILEKEY") && !said.contains("7391"),
            "{said}"
        );
    }

    /// The shape seen on a real account (research, stremio-account-api §10).
    const LIST: &str = r#"{"result":{"_id":"aaaaaaaaaaaaaaaaaaaaaaaa","premiumPrefs":{"userProfiles":{
        "aaaaaaaaaaaaaaaaaaaaaaaa":{"name":"Master Profile","hasPin":false,"canManageAddons":true,"avatar":3},
        "bbbbbbbbbbbbbbbbbbbbbbbb":{"name":"Bea","hasPin":true,"canManageAddons":true,"avatar":1},
        "cccccccccccccccccccccccc":{"name":"Cid","hasPin":false,"canManageAddons":false}}}}}"#;

    #[test]
    fn a_profiles_picture_is_one_of_stremios_twelve_or_none() {
        for (avatar, number) in [
            ("0", Some(0)),
            ("11", Some(11)),
            ("12", None),
            ("-1", None),
            ("1.5", None),
            ("\"3\"", None),
            ("null", None),
        ] {
            let body = format!(
                r#"{{"result":{{"_id":"{MAIN}","premiumPrefs":{{"userProfiles":{{
                "{MAIN}":{{"avatar":{avatar},"gravatar":"https://images.example.org/g.png"}}}}}}}}}}"#
            );
            let list = profiles_from(&serde_json::from_str(&body).unwrap()).unwrap();

            let expected =
                number.map(|n| format!("https://www.stremio.com/images/avatars/avatar-{n}.png"));
            assert_eq!(list.profiles[0].picture, expected, "{avatar}");
        }
    }

    #[test]
    fn the_accounts_own_picture_is_said_only_by_its_own_key() {
        let own = "https://images.example.org/a.png";
        for (parent, said) in [("", Some(own)), (MAIN, None)] {
            let body = json!({ "result": {
                "_id": if parent.is_empty() { MAIN } else { "bbbbbbbbbbbbbbbbbbbbbbbb" },
                "parent_id": parent,
                "avatar": own,
            }});

            let list = profiles_from(&body).unwrap();

            assert_eq!(list.account_avatar.as_deref(), said, "{parent}");
        }
    }

    #[test]
    fn the_profile_list_is_read_from_get_user() {
        let (endpoint, served) = answering(LIST);

        let list = HttpStremio::new()
            .with_endpoint(endpoint)
            .profiles("MAINKEY")
            .expect("a list");

        assert!(served.join().expect("served").starts_with("POST /getUser "));
        assert_eq!((list.main.as_str(), list.key_of.as_str()), (MAIN, MAIN));
        let [main, bea, cid] = &list.profiles[..] else {
            panic!("three profiles: {list:?}");
        };
        assert_eq!(main.name, None);
        assert_eq!(
            (bea.name.as_deref(), bea.has_pin),
            (Some("Bea"), Some(true))
        );
        assert_eq!(
            (cid.has_pin, cid.can_manage_addons),
            (Some(false), Some(false))
        );
    }

    fn listed(user: Value) -> Result<ProfileList, SyncError> {
        profiles_from(&serde_json::json!({ "result": user }))
    }

    #[test]
    fn an_extras_answer_names_main_by_its_parent() {
        let list = listed(serde_json::json!({"_id": PROFILE, "parent_id": MAIN})).expect("a list");

        assert_eq!((list.main.as_str(), list.key_of.as_str()), (MAIN, PROFILE));
        assert!(list.asked_by_additional_profile());
        assert!(list.profiles.is_empty());
    }

    #[test]
    fn what_an_entry_does_not_say_stays_unsaid_and_asks_for_a_pin() {
        for entry in [
            serde_json::json!({}),
            serde_json::json!({"hasPin": null, "name": 3}),
            serde_json::json!({"hasPin": "false"}),
        ] {
            let list = listed(serde_json::json!({
                "_id": MAIN,
                "premiumPrefs": {"userProfiles": {MAIN: entry}}
            }))
            .expect("a list");

            let profile = &list.profiles[0];
            assert!(profile.asks_pin());
            assert_eq!((profile.has_pin, &profile.name), (None, &None));
            assert_eq!(profile.can_manage_addons, None);
        }
    }

    #[test]
    fn a_permission_of_another_shape_is_not_taken_for_one() {
        let list = listed(serde_json::json!({
            "_id": MAIN,
            "premiumPrefs": {"userProfiles": {MAIN: {"canManageAddons": "yes"}}}
        }))
        .expect("a list");

        assert_eq!(list.profiles[0].can_manage_addons, Some(false));
    }

    #[test]
    fn an_answer_of_another_shape_is_no_list_rather_than_a_shorter_one() {
        for user in [
            serde_json::json!(null),
            serde_json::json!({}),
            serde_json::json!({"_id": "has space"}),
            serde_json::json!({"_id": MAIN, "parent_id": 7}),
            serde_json::json!({"_id": MAIN, "premiumPrefs": []}),
            serde_json::json!({"_id": MAIN, "premiumPrefs": {"userProfiles": []}}),
            serde_json::json!({"_id": MAIN, "premiumPrefs": {"userProfiles": {MAIN: 1}}}),
            serde_json::json!({"_id": MAIN, "premiumPrefs": {"userProfiles": {"no id": {}}}}),
        ] {
            assert!(
                matches!(listed(user.clone()), Err(SyncError::Malformed { .. })),
                "{user}"
            );
        }
    }

    #[test]
    fn a_code_is_created_and_read_over_get() {
        let (endpoint, served) =
            answering(r#"{"result":{"code":"AB12","link":"https://link.example.org/AB12"}}"#);
        let code = HttpStremio::new()
            .with_link_endpoint(endpoint)
            .create_code()
            .expect("a code");
        assert_eq!(code.code, "AB12");
        let request = served.join().expect("served");
        assert!(request.starts_with("GET /create?type=Create "), "{request}");

        let (endpoint, served) = answering(r#"{"result":{"authKey":"KEY"}}"#);
        let read = HttpStremio::new()
            .with_link_endpoint(endpoint)
            .read_code("AB12");
        assert_eq!(read, Ok(CodeRead::Approved("KEY".to_owned())));
        let request = served.join().expect("served");
        assert!(
            request.starts_with("GET /read?type=Read&code=AB12 "),
            "{request}"
        );
    }

    #[test]
    fn a_read_that_cannot_be_made_does_not_quote_the_code() {
        // Nothing listens on the port a dropped listener leaves behind.
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|listener| listener.local_addr())
            .expect("a port")
            .port();
        let error = HttpStremio::new()
            .with_link_endpoint(format!("http://127.0.0.1:{port}"))
            .read_code("SECRETCODE")
            .expect_err("nothing listens");

        assert!(matches!(error, SyncError::Unreachable { .. }));
        assert!(!format!("{error:?} {error}").contains("SECRETCODE"));
    }

    #[test]
    fn a_user_may_change_addons_unless_their_profile_says_not() {
        let user = |prefs: Value| {
            user_from(&serde_json::json!({"result": {"_id": "u1", "premiumPrefs": prefs}}))
                .map(|user| user.can_manage_addons)
        };
        assert_eq!(user(Value::Null), Ok(true));
        assert_eq!(user(serde_json::json!({})), Ok(true));
        assert_eq!(
            user(serde_json::json!({"userProfiles": {"other": {"canManageAddons": false}}})),
            Ok(true)
        );
        assert_eq!(
            user(serde_json::json!({"userProfiles": {"u1": {"canManageAddons": false}}})),
            Ok(false)
        );
        for unreadable in [
            serde_json::json!("x"),
            serde_json::json!({"userProfiles": []}),
            serde_json::json!({"userProfiles": {"u1": {"canManageAddons": "no"}}}),
        ] {
            assert!(user(unreadable).is_err());
        }
        assert!(user_from(&serde_json::json!({"result": {}})).is_err());
    }

    #[test]
    fn what_settings_shows_is_read_from_the_user() {
        let user = user_from(&serde_json::json!({"result": {
            "_id": "u1",
            "email": "a@example.org",
            "avatar": "https://images.example.org/a.png",
            "parent_id": "u0",
            "premiumPrefs": {"userProfiles": {
                "u0": {"name": "Other"},
                "u1": {"name": "Ada", "gravatar": "https://images.example.org/g.png"}
            }}
        }}))
        .expect("a user");

        assert_eq!(user.email.as_deref(), Some("a@example.org"));
        assert_eq!(
            user.avatar.as_deref(),
            Some("https://images.example.org/a.png")
        );
        assert_eq!(user.profile_name.as_deref(), Some("Ada"));
        assert!(user.additional_profile);
    }

    #[test]
    fn the_profile_picture_stands_in_for_an_account_with_none() {
        let user = user_from(&serde_json::json!({"result": {
            "_id": "u1",
            "avatar": "",
            "parent_id": null,
            "premiumPrefs": {"userProfiles": {
                "u1": {"gravatar": "https://images.example.org/g.png"}
            }}
        }}))
        .expect("a user");

        assert_eq!(
            user.avatar.as_deref(),
            Some("https://images.example.org/g.png")
        );
        assert!(!user.additional_profile);
    }

    #[test]
    fn the_name_stremio_gives_every_main_profile_is_no_name() {
        let user = user_from(&serde_json::json!({"result": {
            "_id": "u1",
            "premiumPrefs": {"userProfiles": {"u1": {"name": "Master Profile"}}}
        }}))
        .expect("a user");

        assert_eq!(user.profile_name, None);
    }

    #[test]
    fn a_missing_or_odd_word_about_the_person_never_fails_the_read() {
        let user = user_from(&serde_json::json!({"result": {
            "_id": "u1",
            "email": 7,
            "avatar": {"url": "x"},
            "parent_id": [],
            "premiumPrefs": {"userProfiles": {"u1": {"name": 3, "gravatar": false}}}
        }}))
        .expect("a user");

        assert_eq!(
            (user.email, user.avatar, user.profile_name),
            (None, None, None)
        );
        assert!(!user.additional_profile);
    }

    #[test]
    fn the_addon_list_is_read_as_it_came() {
        let entry =
            serde_json::json!({"transportUrl": "https://a.example.org/manifest.json", "odd": 1});
        assert_eq!(
            addons_from(&serde_json::json!({"result": {"addons": [entry], "lastModified": "x"}})),
            Ok(vec![entry.clone()])
        );
    }

    #[test]
    fn an_answer_with_no_addon_list_is_malformed_not_empty() {
        for answer in [
            serde_json::json!({}),
            serde_json::json!({"result": null}),
            serde_json::json!({"result": {}}),
            serde_json::json!({"result": {"addons": null}}),
        ] {
            assert!(
                matches!(addons_from(&answer), Err(SyncError::Malformed { .. })),
                "{answer}"
            );
        }
    }

    #[test]
    fn a_refusal_of_the_list_never_repeats_an_address() {
        let echoed = SyncError::Refused {
            detail: "bad addon https://secret.example.org/manifest.json".to_owned(),
        };
        assert!(!without_addresses(echoed).to_string().contains("secret"));
        let session = SyncError::Refused {
            detail: "Session does not exist".to_owned(),
        };
        assert_eq!(without_addresses(session.clone()), session);
    }
}
