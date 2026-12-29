//! What the app says about the device when it brings the Host up.

use std::path::PathBuf;

use host_core::{DeviceLimits, Mode};
use serde::Deserialize;

/// The values of `host-shell`'s `Parts` that only the app knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub data_dir: PathBuf,
    pub local_data_dir: PathBuf,
    pub version: String,
    pub device_name: Option<String>,
    pub limits: DeviceLimits,
    /// The Torrent engine's program, where the app holds one for this device.
    pub torrent_engine: Option<PathBuf>,
    /// The modes the app has (ADR-0056 §2).
    pub modes: Vec<Mode>,
    /// How many times the device has started, where Android says.
    pub boot_count: Option<i64>,
}

impl Config {
    /// Read the app's JSON, or say in words why it is not one.
    pub fn parse(json: &str) -> Result<Self, String> {
        let refused = |why: String| format!("the app's configuration is not one: {why}");
        let said: Said = serde_json::from_str(json).map_err(|error| refused(error.to_string()))?;
        if said.data_dir.is_empty() || said.local_data_dir.is_empty() {
            return Err(refused("a directory is empty".to_owned()));
        }

        Ok(Self {
            data_dir: said.data_dir.into(),
            local_data_dir: said.local_data_dir.into(),
            version: said.version,
            device_name: said
                .device_name
                .map(|name| name.trim().to_owned())
                .filter(|name| !name.is_empty()),
            limits: DeviceLimits::for_memory(said.memory_bytes),
            // As on the desktop: no file, no torrents (ADR-0058 §5).
            torrent_engine: said
                .torrent_engine
                .map(PathBuf::from)
                .filter(|engine| engine.is_file()),
            modes: said.modes,
            boot_count: said.boot_count.filter(|count| *count >= 0),
        })
    }
}

/// The configuration as the app spells it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Said {
    data_dir: String,
    local_data_dir: String,
    version: String,
    device_name: Option<String>,
    memory_bytes: u64,
    torrent_engine: Option<String>,
    #[serde(default)]
    modes: Vec<Mode>,
    boot_count: Option<i64>,
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    use super::*;

    #[test]
    fn the_apps_words_become_the_hosts_parts_with_the_devices_limits() {
        let config = Config::parse(
            r#"{"dataDir":"/data/a","localDataDir":"/data/b","version":"0.1.7",
                "deviceName":"Living room","memoryBytes":1000000000,
                "modes":["receiver"],"bootCount":7}"#,
        )
        .unwrap();

        assert_eq!(
            config,
            Config {
                data_dir: "/data/a".into(),
                local_data_dir: "/data/b".into(),
                version: "0.1.7".to_owned(),
                device_name: Some("Living room".to_owned()),
                limits: DeviceLimits::for_memory(1_000_000_000),
                torrent_engine: None,
                modes: vec![Mode::Receiver],
                boot_count: Some(7),
            }
        );
    }

    #[test]
    fn a_device_need_not_have_a_name() {
        for name in ["", r#","deviceName":null"#, r#","deviceName":" ""#] {
            let json = format!(
                r#"{{"dataDir":"/a","localDataDir":"/b","version":"1","memoryBytes":2000000000{name}}}"#
            );
            assert_eq!(Config::parse(&json).unwrap().device_name, None, "{name}");
        }
    }

    #[test]
    fn the_torrent_engine_is_the_file_the_app_names_and_none_where_there_is_no_file() {
        let directory = tempfile::tempdir().unwrap();
        let engine = directory.path().join("libstreamingapp_torrent.so");
        std::fs::write(&engine, b"binary").unwrap();
        let said = |torrent_engine: Value| {
            let json = json!({
                "dataDir": "/a",
                "localDataDir": "/b",
                "version": "1",
                "memoryBytes": 1,
                "torrentEngine": torrent_engine,
            });
            Config::parse(&json.to_string()).unwrap().torrent_engine
        };

        assert_eq!(said(json!(engine)), Some(engine.clone()));
        assert_eq!(said(Value::Null), None);
        assert_eq!(said(json!("")), None);
        assert_eq!(said(json!(directory.path())), None, "a directory");
        assert_eq!(said(json!(directory.path().join("absent"))), None);
    }

    #[test]
    fn what_is_missing_is_refused_in_words() {
        for json in [
            "",
            "{}",
            r#"{"dataDir":"","localDataDir":"/b","version":"1","memoryBytes":1}"#,
            r#"{"dataDir":"/a","localDataDir":"","version":"1","memoryBytes":1}"#,
            r#"{"dataDir":"/a","localDataDir":"/b","version":"1"}"#,
        ] {
            let why = Config::parse(json).unwrap_err();
            assert!(why.contains("configuration"), "{json}: {why}");
        }
    }
}
