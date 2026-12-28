//! What the Kotlin app says Media3 is doing, folded into the Host's
//! [`Observation`].

use host_core::{
    Aspect, Buffered, Chapter, CropRectangle, Observation, PlaybackState, Statistics, Track,
    TrackId, TrackKind, VideoSize, MAX_STRING_LEN,
};
use serde_json::Value;

/// Said in place of a failure whose words held an address: they reach every
/// paired client, and a Stream's address can carry the owner's session.
const UNSAID: &str = "the device could not play that Stream";

/// One report: which open it is about, and what was seen. Nothing where the
/// words make no sense. A field absent, null or nonsense says nothing.
pub fn parse(report: &str) -> Option<(u64, Observation)> {
    let said: Value = serde_json::from_str(report).ok()?;
    let open = said["open"].as_u64()?;
    let state = match said["state"].as_str()? {
        "idle" => PlaybackState::Idle,
        "opening" => PlaybackState::Opening,
        "playing" => PlaybackState::Playing,
        "paused" => PlaybackState::Paused,
        "ended" => PlaybackState::Ended,
        _ => return None,
    };

    // A Stream that failed leaves nothing playing, whatever else is said.
    if let Some(words) = word(&said["failure"]) {
        let failure = if words.contains("://") {
            UNSAID.to_owned()
        } else {
            words
        };
        let failed = Observation {
            failure: Some(failure),
            ..Observation::idle()
        };
        return Some((open, failed));
    }

    let loaded = matches!(
        state,
        PlaybackState::Playing | PlaybackState::Paused | PlaybackState::Ended
    );
    let chapters = chapters(&said["chapters"]);
    let observation = Observation {
        state,
        position: seconds(&said["position"]),
        duration: seconds(&said["duration"]).filter(|seconds| *seconds > 0.0),
        buffered: buffered(&said["buffered"]),
        stalled: flag(&said["stalled"]).unwrap_or(false),
        failure: None,
        tracks: said["tracks"]
            .as_array()
            .map(|tracks| tracks.iter().filter_map(track).collect()),
        // The app does not say: it fetches each file itself.
        failed_subtitles: 0,
        chapter: said["chapter"]
            .as_u64()
            .and_then(|index| usize::try_from(index).ok())
            .filter(|index| *index < chapters.len()),
        chapters,
        speed: said["speed"].as_f64().filter(|rate| *rate > 0.0),
        volume: said["volume"]
            .as_f64()
            .filter(|level| (0.0..=130.0).contains(level)),
        muted: flag(&said["muted"]),
        subtitle_delay: said["subtitleDelay"].as_f64(),
        crop: crop(&said["crop"]),
        // No override is the Stream's own shape, where there is a picture.
        aspect: match said["aspect"].as_f64() {
            Some(value) if value > 0.0 => Some(Aspect::Ratio { value }),
            _ => loaded.then_some(Aspect::Source),
        },
        resolution: resolution(&said["resolution"]),
        statistics: statistics(&said["statistics"]),
    };
    Some((open, observation))
}

fn word(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|word| !word.is_empty() && word.len() <= MAX_STRING_LEN)
        .map(str::to_owned)
}

fn flag(value: &Value) -> Option<bool> {
    value.as_bool()
}

/// A moment or a length: never before the start.
fn seconds(value: &Value) -> Option<f64> {
    value.as_f64().filter(|seconds| *seconds >= 0.0)
}

fn pixels(value: &Value) -> Option<u32> {
    value.as_u64().and_then(|pixels| u32::try_from(pixels).ok())
}

fn buffered(value: &Value) -> Option<Buffered> {
    let start = seconds(&value["start"])?;
    let end = seconds(&value["end"]).filter(|end| *end >= start)?;
    Some(Buffered { start, end })
}

fn track(value: &Value) -> Option<Track> {
    let kind = match value["kind"].as_str()? {
        "audio" => TrackKind::Audio,
        "subtitle" => TrackKind::Subtitle,
        _ => return None,
    };
    let is = |name: &str| flag(&value[name]).unwrap_or(false);
    let track = Track {
        id: TrackId::new(value["id"].as_i64()?)?,
        kind,
        language: word(&value["language"]),
        title: word(&value["title"]),
        codec: word(&value["codec"]),
        embedded: flag(&value["embedded"]).unwrap_or(true),
        selected: is("selected"),
        default: is("default"),
        forced: is("forced"),
        hearing_impaired: is("hearingImpaired"),
    };
    Some(track)
}

/// Numbered by where each stands in the list kept, which is what the Host's
/// own `chapter` counts.
fn chapters(value: &Value) -> Vec<Chapter> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|chapter| Some((seconds(&chapter["time"])?, word(&chapter["title"]))))
        .enumerate()
        .map(|(index, (time, title))| Chapter { index, title, time })
        .collect()
}

fn crop(value: &Value) -> Option<CropRectangle> {
    Some(CropRectangle {
        width: pixels(&value["width"]).filter(|width| *width > 0)?,
        height: pixels(&value["height"]).filter(|height| *height > 0)?,
        x: pixels(&value["x"])?,
        y: pixels(&value["y"])?,
    })
}

fn resolution(value: &Value) -> Option<VideoSize> {
    Some(VideoSize {
        width: pixels(&value["width"]).filter(|width| *width > 0)?,
        height: pixels(&value["height"]).filter(|height| *height > 0)?,
    })
}

fn statistics(value: &Value) -> Option<Statistics> {
    let statistics = Statistics {
        bitrate: value["bitrate"].as_u64(),
        dropped_frames: value["droppedFrames"].as_u64(),
        hardware_decode: word(&value["hardwareDecode"]),
    };
    let said = statistics.bitrate.is_some()
        || statistics.dropped_frames.is_some()
        || statistics.hardware_decode.is_some();
    said.then_some(statistics)
}

#[cfg(test)]
mod tests {
    use host_core::{
        Aspect, Buffered, Chapter, CropRectangle, PlaybackState, Statistics, Track, TrackId,
        TrackKind, VideoSize, MAX_STRING_LEN,
    };

    use super::*;

    fn seen(report: &str) -> Observation {
        parse(report).expect("a report").1
    }

    #[test]
    fn a_whole_report_is_the_observation_it_describes() {
        let (open, observation) = parse(
            r#"{"open":3,"state":"playing","position":12.5,"duration":5400,
                "buffered":{"start":12,"end":60},"stalled":true,"failure":null,
                "tracks":[{"id":1,"kind":"audio","language":"en","title":"Main","codec":"dts",
                  "embedded":true,"selected":true,"default":true,"forced":false,"hearingImpaired":false},
                  {"id":2,"kind":"subtitle","embedded":false,"hearingImpaired":true,"forced":true}],
                "chapters":[{"index":0,"title":"One","time":0},{"index":1,"title":null,"time":600}],
                "chapter":1,"speed":1.5,"volume":80,"muted":false,"subtitleDelay":-0.5,
                "crop":{"width":1920,"height":800,"x":0,"y":140},"aspect":2.35,
                "resolution":{"width":1920,"height":1080},
                "statistics":{"bitrate":9000000,"droppedFrames":2,"hardwareDecode":"mediacodec"}}"#,
        )
        .unwrap();

        assert_eq!(open, 3);
        assert_eq!(
            observation,
            Observation {
                state: PlaybackState::Playing,
                position: Some(12.5),
                duration: Some(5400.0),
                buffered: Some(Buffered {
                    start: 12.0,
                    end: 60.0
                }),
                stalled: true,
                failure: None,
                tracks: Some(vec![
                    Track {
                        id: TrackId::new(1).unwrap(),
                        kind: TrackKind::Audio,
                        language: Some("en".to_owned()),
                        title: Some("Main".to_owned()),
                        codec: Some("dts".to_owned()),
                        embedded: true,
                        selected: true,
                        default: true,
                        forced: false,
                        hearing_impaired: false,
                    },
                    Track {
                        id: TrackId::new(2).unwrap(),
                        kind: TrackKind::Subtitle,
                        language: None,
                        title: None,
                        codec: None,
                        embedded: false,
                        selected: false,
                        default: false,
                        forced: true,
                        hearing_impaired: true,
                    },
                ]),
                failed_subtitles: 0,
                chapters: vec![
                    Chapter {
                        index: 0,
                        title: Some("One".to_owned()),
                        time: 0.0
                    },
                    Chapter {
                        index: 1,
                        title: None,
                        time: 600.0
                    },
                ],
                chapter: Some(1),
                speed: Some(1.5),
                volume: Some(80.0),
                muted: Some(false),
                subtitle_delay: Some(-0.5),
                crop: Some(CropRectangle {
                    width: 1920,
                    height: 800,
                    x: 0,
                    y: 140
                }),
                aspect: Some(Aspect::Ratio { value: 2.35 }),
                resolution: Some(VideoSize {
                    width: 1920,
                    height: 1080
                }),
                statistics: Some(Statistics {
                    bitrate: Some(9_000_000),
                    dropped_frames: Some(2),
                    hardware_decode: Some("mediacodec".to_owned()),
                }),
            }
        );
    }

    #[test]
    fn absent_and_null_are_the_same_and_say_nothing() {
        let bare = seen(r#"{"open":1,"state":"opening"}"#);
        let nulls = seen(
            r#"{"open":1,"state":"opening","position":null,"duration":null,"buffered":null,
                "stalled":null,"failure":null,"tracks":null,"chapters":null,"chapter":null,
                "speed":null,"volume":null,"muted":null,"subtitleDelay":null,"crop":null,
                "aspect":null,"resolution":null,"statistics":null}"#,
        );

        let opening = Observation {
            state: PlaybackState::Opening,
            ..Observation::idle()
        };
        assert_eq!(bare, opening);
        assert_eq!(nulls, opening);
    }

    #[test]
    fn a_picture_with_no_override_has_the_streams_own_shape() {
        for state in ["playing", "paused", "ended"] {
            let report = format!(r#"{{"open":1,"state":"{state}"}}"#);
            assert_eq!(seen(&report).aspect, Some(Aspect::Source), "{state}");
        }
        assert_eq!(seen(r#"{"open":1,"state":"idle"}"#).aspect, None);
    }

    #[test]
    fn tracks_said_to_be_none_are_not_tracks_not_said() {
        assert_eq!(
            seen(r#"{"open":1,"state":"playing","tracks":[]}"#).tracks,
            Some(Vec::new())
        );
        assert_eq!(seen(r#"{"open":1,"state":"playing"}"#).tracks, None);
    }

    #[test]
    fn a_report_that_names_no_open_or_no_state_is_refused() {
        for report in [
            "",
            "not json",
            "[]",
            "null",
            r#"{"state":"playing"}"#,
            r#"{"open":"3","state":"playing"}"#,
            r#"{"open":-1,"state":"playing"}"#,
            r#"{"open":3}"#,
            r#"{"open":3,"state":"dancing"}"#,
        ] {
            assert_eq!(parse(report), None, "{report}");
        }
    }

    #[test]
    fn a_nonsense_value_is_left_out_and_the_rest_stands() {
        let observation = seen(
            r#"{"open":1,"state":"playing","position":-3,"duration":0,
                "buffered":{"start":9,"end":2},"stalled":"yes",
                "tracks":[{"id":0,"kind":"audio"},{"id":2,"kind":"video"},{"kind":"audio"},7,
                  {"id":3,"kind":"audio"}],
                "chapters":[{"title":"no time"},{"time":5}],"chapter":9,
                "speed":0,"volume":500,"muted":1,"subtitleDelay":"late",
                "crop":{"width":0,"height":800,"x":0,"y":0},"aspect":-1,
                "resolution":{"width":0,"height":1080},
                "statistics":{"bitrate":-4,"droppedFrames":"many","hardwareDecode":true}}"#,
        );

        assert_eq!(
            observation,
            Observation {
                state: PlaybackState::Playing,
                tracks: Some(vec![Track {
                    id: TrackId::new(3).unwrap(),
                    kind: TrackKind::Audio,
                    language: None,
                    title: None,
                    codec: None,
                    embedded: true,
                    selected: false,
                    default: false,
                    forced: false,
                    hearing_impaired: false,
                }]),
                // Numbered by where they stand in what was kept.
                chapters: vec![Chapter {
                    index: 0,
                    title: None,
                    time: 5.0
                }],
                aspect: Some(Aspect::Source),
                ..Observation::idle()
            }
        );
    }

    #[test]
    fn a_failure_leaves_nothing_playing_and_keeps_its_words() {
        let observation =
            seen(r#"{"open":2,"state":"opening","position":4,"tracks":[],"failure":"no decoder"}"#);

        assert_eq!(
            observation,
            Observation {
                failure: Some("no decoder".to_owned()),
                ..Observation::idle()
            }
        );
    }

    #[test]
    fn words_that_hold_an_address_never_reach_the_host() {
        let observation = seen(
            r#"{"open":2,"state":"idle","failure":"403 for https://example.test/secret-token"}"#,
        );

        let words = observation.failure.unwrap();
        assert!(!words.contains("secret-token"), "{words}");
        assert!(!words.is_empty());
    }

    #[test]
    fn a_word_too_long_to_hold_is_left_out() {
        let long = "a".repeat(MAX_STRING_LEN + 1);
        let observation = seen(&format!(
            r#"{{"open":1,"state":"playing","tracks":[{{"id":1,"kind":"audio","title":"{long}"}}],
                "chapters":[{{"time":0,"title":"{long}"}}]}}"#
        ));

        assert_eq!(observation.tracks.unwrap()[0].title, None);
        assert_eq!(observation.chapters[0].title, None);
    }
}
