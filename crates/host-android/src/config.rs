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
    /// The modes the app has (ADR-0056 §2).
    pub modes: Vec<Mode>,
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
            modes: said.modes,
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
    #[serde(default)]
    modes: Vec<Mode>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_apps_words_become_the_hosts_parts_with_the_devices_limits() {
        let config = Config::parse(
            r#"{"dataDir":"/data/a","localDataDir":"/data/b","version":"0.1.7",
                "deviceName":"Living room","memoryBytes":1000000000,
                "modes":["receiver"]}"#,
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
                modes: vec![Mode::Receiver],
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
