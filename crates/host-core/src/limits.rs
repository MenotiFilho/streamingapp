//! What the device a Host runs on can take (ADR-0058 §3).
//!
//! A computer is told nothing and keeps every default and every bound. A shell
//! on a small device tells the Host, which holds the Stream buffer and the
//! Torrent cache under the device's ceilings and reads no Title ahead while
//! something plays.

use serde::{Deserialize, Serialize};

use crate::preferences::{
    InvalidStreamBuffer, InvalidTorrentCache, Preferences, StreamBuffer, TorrentCache,
};

/// The ceilings of one device. Each is also its default: every default of a
/// computer is above them, so a preference nobody chose lands on the ceiling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeviceLimits {
    stream_buffer_megabytes: u64,
    torrent_cache_megabytes: u64,
}

impl DeviceLimits {
    /// Below this a device was sold with under 2 GB. Not 2 GB itself: a system
    /// reports less than the device holds, about 1 GB of a stick sold with 1
    /// and 1.9 of one sold with 2.
    const SMALL_BELOW_BYTES: u64 = 1_500_000_000;

    /// The limits of a device whose system reports `bytes` of memory.
    pub fn for_memory(bytes: u64) -> Self {
        let (stream_buffer_megabytes, torrent_cache_megabytes) = if bytes < Self::SMALL_BELOW_BYTES
        {
            (64, 256)
        } else {
            (128, 512)
        };
        Self {
            stream_buffer_megabytes,
            torrent_cache_megabytes,
        }
    }

    pub fn stream_buffer_megabytes(&self) -> u64 {
        self.stream_buffer_megabytes
    }

    pub fn torrent_cache_megabytes(&self) -> u64 {
        self.torrent_cache_megabytes
    }

    /// Bring preferences that were stored or imported down to the ceilings.
    pub(crate) fn fit(&self, preferences: &mut Preferences) {
        let buffer = preferences.stream_buffer();
        if buffer.megabytes() > self.stream_buffer_megabytes {
            preferences.set_stream_buffer(
                StreamBuffer::parse(buffer.seconds(), self.stream_buffer_megabytes)
                    .expect("a ceiling is a Stream buffer size"),
            );
        }
        if preferences.torrent_cache().megabytes() > self.torrent_cache_megabytes {
            preferences.set_torrent_cache(
                TorrentCache::parse(self.torrent_cache_megabytes)
                    .expect("a ceiling is a Torrent cache size"),
            );
        }
    }

    /// Refuse a Stream buffer a client asks for above the ceiling.
    pub(crate) fn check_stream_buffer(
        &self,
        buffer: StreamBuffer,
    ) -> Result<(), InvalidStreamBuffer> {
        if buffer.megabytes() <= self.stream_buffer_megabytes {
            return Ok(());
        }
        Err(InvalidStreamBuffer {
            detail: format!(
                "this device takes a Stream buffer of at most {} MB",
                self.stream_buffer_megabytes
            ),
        })
    }

    /// The same for the Torrent cache.
    pub(crate) fn check_torrent_cache(
        &self,
        cache: TorrentCache,
    ) -> Result<(), InvalidTorrentCache> {
        if cache.megabytes() <= self.torrent_cache_megabytes {
            return Ok(());
        }
        Err(InvalidTorrentCache {
            detail: format!(
                "this device takes a Torrent cache of at most {} MB",
                self.torrent_cache_megabytes
            ),
        })
    }
}
