//! What the Host tells the Player, spelled as the JSON the Kotlin app reads.

use host_core::{Aspect, Crop, SeekTarget, StreamUrl, Telling};
use serde_json::{json, Value};

/// One command for the Player.
///
/// It can carry a Stream's address, so its `Debug` names the command and
/// nothing else.
#[derive(Clone, PartialEq)]
pub struct Command(Value);

impl std::fmt::Debug for Command {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = self.0["do"].as_str().unwrap_or_default();
        f.debug_tuple("Command").field(&name).finish()
    }
}

impl Command {
    /// The wire form, address and all: for the Java side and nothing else.
    pub fn to_json(&self) -> String {
        self.0.to_string()
    }

    /// Open `url`, `start` seconds in. `open` is the number reports name.
    pub fn open(open: u64, url: &StreamUrl, start: Option<f64>) -> Self {
        Self(json!({"do": "open", "open": open, "url": url.as_str(), "start": start}))
    }

    /// Let the Stream of open number `open` go.
    pub fn stop(open: u64) -> Self {
        Self(json!({"do": "stop", "open": open}))
    }

    /// One telling, or nothing where the Player has no such control. No
    /// wildcard: a new telling is spelled here or does not build.
    pub fn telling(telling: &Telling) -> Option<Self> {
        Some(Self(match telling {
            Telling::Pause(on) => json!({"do": "pause", "on": on}),
            Telling::Seek(SeekTarget::To { seconds }) => {
                json!({"do": "seek_to", "seconds": seconds})
            }
            Telling::Seek(SeekTarget::By { seconds }) => {
                json!({"do": "seek_by", "seconds": seconds})
            }
            Telling::AudioTrack(id) => json!({"do": "audio_track", "id": id}),
            Telling::SubtitleTrack(id) => json!({"do": "subtitle_track", "id": id}),
            Telling::SubtitleDelay { seconds } => {
                json!({"do": "subtitle_delay", "seconds": seconds})
            }
            Telling::Speed { rate } => json!({"do": "speed", "rate": rate}),
            Telling::Volume { level } => json!({"do": "volume", "level": level}),
            Telling::Muted(on) => json!({"do": "muted", "on": on}),
            Telling::Chapter(to) => json!({"do": "chapter", "to": to}),
            Telling::Crop(Crop::Off) => json!({"do": "crop", "rectangle": null}),
            Telling::Crop(Crop::Rectangle {
                width,
                height,
                x,
                y,
            }) => json!({
                "do": "crop",
                "rectangle": {"width": width, "height": height, "x": x, "y": y},
            }),
            // The Host refuses it first: this Player says it has none.
            Telling::Autocrop => return None,
            Telling::Aspect(Aspect::Source) => json!({"do": "aspect", "ratio": null}),
            Telling::Aspect(Aspect::Ratio { value }) => json!({"do": "aspect", "ratio": value}),
            Telling::PictureCovered { bottom } => {
                json!({"do": "picture_covered", "bottom": bottom})
            }
            Telling::SubtitleLanguages(languages) => {
                json!({"do": "subtitle_languages", "languages": languages})
            }
            Telling::AudioLanguages(languages) => {
                json!({"do": "audio_languages", "languages": languages})
            }
            Telling::SubtitleColor(color) => json!({"do": "subtitle_color", "color": color}),
            Telling::SubtitleScale(scale) => json!({"do": "subtitle_scale", "scale": scale}),
            Telling::StreamBuffer(buffer) => json!({
                "do": "stream_buffer",
                "megabytes": buffer.megabytes(),
                "seconds": buffer.seconds(),
            }),
            Telling::AddSubtitle {
                url,
                title,
                language,
            } => json!({
                "do": "add_subtitle",
                "url": url.as_str(),
                "title": title,
                "language": language,
            }),
        }))
    }
}

#[cfg(test)]
mod tests {
    use host_core::{
        ChapterStep, LanguageList, StreamBuffer, SubtitleColor, SubtitleScale, TrackId,
    };

    use super::*;

    fn said(command: Command) -> Value {
        serde_json::from_str(&command.to_json()).unwrap()
    }

    fn url() -> StreamUrl {
        StreamUrl::parse("https://example.test/secret-token/film.mkv").unwrap()
    }

    #[test]
    fn an_open_names_its_number_its_address_and_where_to_start() {
        assert_eq!(
            said(Command::open(3, &url(), Some(12.5))),
            json!({"do": "open", "open": 3, "url": url().as_str(), "start": 12.5})
        );
        assert_eq!(
            said(Command::open(4, &url(), None)),
            json!({"do": "open", "open": 4, "url": url().as_str(), "start": null})
        );
        assert_eq!(said(Command::stop(4)), json!({"do": "stop", "open": 4}));
    }

    #[test]
    fn every_telling_is_spelled_as_the_app_reads_it() {
        let track = TrackId::new(2).unwrap();
        let cases = [
            (Telling::Pause(true), json!({"do": "pause", "on": true})),
            (
                Telling::Seek(SeekTarget::To { seconds: 60.0 }),
                json!({"do": "seek_to", "seconds": 60.0}),
            ),
            (
                Telling::Seek(SeekTarget::By { seconds: -10.0 }),
                json!({"do": "seek_by", "seconds": -10.0}),
            ),
            (
                Telling::AudioTrack(track),
                json!({"do": "audio_track", "id": 2}),
            ),
            (
                Telling::SubtitleTrack(Some(track)),
                json!({"do": "subtitle_track", "id": 2}),
            ),
            (
                Telling::SubtitleTrack(None),
                json!({"do": "subtitle_track", "id": null}),
            ),
            (
                Telling::SubtitleDelay { seconds: -1.5 },
                json!({"do": "subtitle_delay", "seconds": -1.5}),
            ),
            (
                Telling::Speed { rate: 1.25 },
                json!({"do": "speed", "rate": 1.25}),
            ),
            (
                Telling::Volume { level: 130.0 },
                json!({"do": "volume", "level": 130.0}),
            ),
            (Telling::Muted(true), json!({"do": "muted", "on": true})),
            (
                Telling::Chapter(ChapterStep::Next),
                json!({"do": "chapter", "to": {"kind": "next"}}),
            ),
            (
                Telling::Chapter(ChapterStep::At { index: 4 }),
                json!({"do": "chapter", "to": {"kind": "at", "index": 4}}),
            ),
            (
                Telling::Crop(Crop::Off),
                json!({"do": "crop", "rectangle": null}),
            ),
            (
                Telling::Crop(Crop::Rectangle {
                    width: 1920,
                    height: 800,
                    x: 0,
                    y: 140,
                }),
                json!({"do": "crop", "rectangle": {"width": 1920, "height": 800, "x": 0, "y": 140}}),
            ),
            (
                Telling::Aspect(Aspect::Source),
                json!({"do": "aspect", "ratio": null}),
            ),
            (
                Telling::Aspect(Aspect::Ratio { value: 2.35 }),
                json!({"do": "aspect", "ratio": 2.35}),
            ),
            (
                Telling::PictureCovered { bottom: 0.25 },
                json!({"do": "picture_covered", "bottom": 0.25}),
            ),
            (
                Telling::SubtitleColor(SubtitleColor::parse("#FFFF00").unwrap()),
                json!({"do": "subtitle_color", "color": "#FFFF00"}),
            ),
            (
                Telling::SubtitleScale(SubtitleScale::parse(1.5).unwrap()),
                json!({"do": "subtitle_scale", "scale": 1.5}),
            ),
            (
                Telling::SubtitleLanguages(LanguageList::parse(&["pt-BR", "en"]).unwrap()),
                json!({"do": "subtitle_languages", "languages": ["pt-BR", "en"]}),
            ),
            (
                Telling::AudioLanguages(LanguageList::empty()),
                json!({"do": "audio_languages", "languages": []}),
            ),
            (
                Telling::StreamBuffer(StreamBuffer::parse(60, 64).unwrap()),
                json!({"do": "stream_buffer", "megabytes": 64, "seconds": 60}),
            ),
            (
                Telling::AddSubtitle {
                    url: url(),
                    title: None,
                    language: Some("pt".to_owned()),
                },
                json!({"do": "add_subtitle", "url": url().as_str(), "title": null, "language": "pt"}),
            ),
        ];

        for (telling, expected) in cases {
            assert_eq!(said(Command::telling(&telling).unwrap()), expected);
        }
    }

    #[test]
    fn autocrop_is_no_command() {
        assert_eq!(Command::telling(&Telling::Autocrop), None);
    }

    #[test]
    fn a_commands_debug_names_it_and_never_prints_an_address() {
        let open = format!("{:?}", Command::open(1, &url(), None));
        let added = Command::telling(&Telling::AddSubtitle {
            url: url(),
            title: None,
            language: None,
        });

        assert!(open.contains("open"), "{open}");
        for printed in [open, format!("{added:?}")] {
            assert!(!printed.contains("secret-token"), "{printed}");
            assert!(!printed.contains("example.test"), "{printed}");
        }
    }
}
