//! Whether a client can play a file as it is, going by the `DeviceProfile` it sent, and what to
//! turn the file into otherwise.

use sable_encoding::{hls::SegmentFormat, stream_builder::ContainerHelper};
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use super::dto::{MediaSource, Stream};
use crate::streaming::{AudioCodec, AudioContainer};

/// Lists are separated by commas. One that begins with `-` is of what is *not* supported, and
/// a missing one means anything goes.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct DeviceProfile {
    pub maxstreamingbitrate: Option<i64>,
    directplayprofiles: Vec<DirectPlayProfile>,
    /// A client that leaves this out takes anything. An empty list means it takes nothing.
    transcodingprofiles: Option<Vec<TranscodingProfile>>,
    codecprofiles: Vec<CodecProfile>,
    subtitleprofiles: Vec<SubtitleProfile>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct DirectPlayProfile {
    container: Option<String>,
    audiocodec: Option<String>,
    videocodec: Option<String>,
    r#type: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct TranscodingProfile {
    r#type: Option<String>,
    /// `hls` or `http`.
    protocol: Option<String>,
    container: Option<String>,
    videocodec: Option<String>,
    audiocodec: Option<String>,
    #[serde(deserialize_with = "number")]
    maxaudiochannels: Option<u32>,
    /// `Streaming`, or `Static` for files to keep.
    context: Option<String>,
    conditions: Vec<Condition>,
}

/// A number that Jellyfin declares as text, and that some clients send as a number after all.
fn number<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<u32>, D::Error> {
    Ok(match Value::deserialize(deserializer)? {
        Value::String(text) => text.trim().parse().ok(),
        Value::Number(number) => number.as_u64().and_then(|n| u32::try_from(n).ok()),
        _ => None,
    })
}

/// A way in which Bopfin can deliver something that it converts. The picture is always H.264.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    Hls(SegmentFormat, AudioCodec),
    /// One response that lasts as long as the track.
    Http(AudioContainer, AudioCodec),
}

impl Output {
    /// What Jellyfin calls the container, first of all, and other names for it.
    fn containers(self) -> &'static str {
        match self {
            Self::Hls(SegmentFormat::Fmp4, _) => FMP4,
            Self::Hls(..) => "ts,mpegts",
            Self::Http(container, _) => container.names(),
        }
    }

    pub fn container(self) -> &'static str {
        self.containers().split(',').next().unwrap_or_default()
    }

    pub fn protocol(self) -> &'static str {
        match self {
            Self::Hls(..) => "hls",
            Self::Http(..) => "http",
        }
    }

    pub fn codec(self) -> AudioCodec {
        match self {
            Self::Hls(_, codec) | Self::Http(_, codec) => codec,
        }
    }
}

const FMP4: &str = "mp4,m4s,fmp4";

/// The kind of segments that a client asks for by the name of a container.
pub fn segment_format(container: &str) -> SegmentFormat {
    let is_fmp4 = ContainerHelper::contains(Some(FMP4), Some(container));
    if is_fmp4 { SegmentFormat::Fmp4 } else { SegmentFormat::MpegTs }
}

/// Beginning with what most players can play.
const VIDEO_OUTPUTS: &[Output] = &[
    Output::Hls(SegmentFormat::MpegTs, AudioCodec::Aac),
    Output::Hls(SegmentFormat::Fmp4, AudioCodec::Aac),
    Output::Hls(SegmentFormat::MpegTs, AudioCodec::Mp3),
    Output::Hls(SegmentFormat::Fmp4, AudioCodec::Opus),
];
const AUDIO_OUTPUTS: &[Output] = &[
    Output::Http(AudioContainer::Adts, AudioCodec::Aac),
    Output::Hls(SegmentFormat::MpegTs, AudioCodec::Aac),
    Output::Hls(SegmentFormat::Fmp4, AudioCodec::Aac),
    Output::Http(AudioContainer::Mp3, AudioCodec::Mp3),
    Output::Hls(SegmentFormat::MpegTs, AudioCodec::Mp3),
    Output::Http(AudioContainer::Ogg, AudioCodec::Opus),
    Output::Hls(SegmentFormat::Fmp4, AudioCodec::Opus),
    Output::Http(AudioContainer::Mp4, AudioCodec::Aac),
    Output::Http(AudioContainer::Webm, AudioCodec::Opus),
    Output::Http(AudioContainer::Flac, AudioCodec::Flac),
    Output::Hls(SegmentFormat::Fmp4, AudioCodec::Flac),
];

/// What a file is going to be turned into for a client, and what the client says about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Conversion {
    pub output: Output,
    pub max_channels: Option<i64>,
    pub max_width: Option<i64>,
    pub max_height: Option<i64>,
    pub max_video_bitrate: Option<i64>,
    pub max_audio_bitrate: Option<i64>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct CodecProfile {
    /// `Video`, `VideoAudio` for the sound of a video, or `Audio`.
    r#type: Option<String>,
    codec: Option<String>,
    container: Option<String>,
    conditions: Vec<Condition>,
    /// When the profile applies at all.
    applyconditions: Vec<Condition>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Condition {
    condition: Option<String>,
    property: Option<String>,
    value: Option<String>,
    isrequired: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct SubtitleProfile {
    format: Option<String>,
    method: Option<String>,
}

/// Names under which clients know the format of a file.
fn containers(extension: &str) -> &str {
    match extension {
        "mkv" => "mkv,matroska",
        "m4v" => "m4v,mp4",
        "mov" => "mov,mp4",
        "m2ts" | "mts" | "ts" => "ts,mpegts,m2ts",
        "divx" => "avi",
        "ogm" => "ogm,ogg",
        "mpg" | "mpeg" => "mpeg,mpg",
        "opus" | "oga" => "opus,ogg,oga",
        "m4a" => "m4a,mp4",
        "m4b" | "alac" => "m4b,m4a,mp4",
        other => other,
    }
}

/// Whether a file with this extension and sound is one that a client asks for: by the name of a
/// container, and possibly those of the codecs in there, all separated by `|`.
pub fn is_wanted(entry: &str, extension: &str, codec: &str) -> bool {
    let (container, codecs) = entry.split_once('|').map_or((entry, None), |(name, codecs)| (name, Some(codecs)));
    ContainerHelper::contains(Some(container), Some(containers(extension)))
        && codecs.is_none_or(|codecs| codecs.split('|').any(|name| name.trim().eq_ignore_ascii_case(codec)))
}

/// A codec that is not known, because the file could not be examined, is given a chance.
fn takes(list: Option<&str>, codec: Option<&str>) -> bool {
    codec.is_none_or(|codec| ContainerHelper::contains(list, Some(codec)))
}

/// Standard Jellyfin codec profile name derived from the probed codec, bit depth and pixel format.
fn video_profile(stream: &Stream) -> Option<&'static str> {
    let codec = stream.codec.to_ascii_lowercase();
    let pix = stream.pixel_format.as_deref().unwrap_or_default().to_ascii_lowercase();
    let depth = stream.bit_depth.or_else(|| {
        if pix.contains("p12") || pix.contains("12le") || pix.contains("12be") {
            Some(12)
        } else if pix.contains("p10") || pix.contains("10le") || pix.contains("10be") {
            Some(10)
        } else if !pix.is_empty() {
            Some(8)
        } else {
            None
        }
    });
    match codec.as_str() {
        "hevc" | "h265" => match depth? {
            10 if pix.contains("444") || pix.contains("422") => Some("rext"),
            10 => Some("main 10"),
            12 => Some("main 12"),
            8 => Some("main"),
            _ => None,
        },
        "h264" | "avc" => match depth? {
            10.. => Some("high 10"),
            8 if pix.contains("444") => Some("high 4:4:4 predictive"),
            8 if pix.contains("422") => Some("high 4:2:2"),
            8 => Some("high"),
            _ => None,
        },
        "vp9" => match depth? {
            10.. => Some("profile 2"),
            8 => Some("profile 0"),
            _ => None,
        },
        "av1" => match depth? {
            12 => Some("professional"),
            _ if pix.contains("444") => Some("high"),
            _ if pix.contains("422") => Some("professional"),
            8 | 10 => Some("main"),
            _ => None,
        },
        _ => None,
    }
}

impl Condition {
    fn is_met(&self, source: &MediaSource, stream: &Stream) -> bool {
        let is = |name: &str| self.property.as_deref().is_some_and(|p| p.eq_ignore_ascii_case(name));
        let wanted = self.value.as_deref().unwrap_or_default();
        let number = [
            ("Width", stream.width),
            ("Height", stream.height),
            ("VideoBitDepth", stream.bit_depth),
            ("VideoBitrate", source.bitrate),
            ("AudioChannels", stream.channels),
            ("AudioSampleRate", stream.sample_rate),
        ]
        .into_iter()
        .find_map(|(name, value)| value.filter(|_| is(name)));
        let text = if is("VideoRangeType") {
            Some(stream.video_range_type.to_owned())
        } else if is("VideoRange") {
            Some(stream.video_range.to_owned())
        } else if is("VideoProfile") {
            video_profile(stream).map(str::to_owned)
        } else if is("IsInterlaced") {
            Some(stream.is_interlaced.to_string())
        } else {
            None
        };
        // What Bopfin does not know about a file only rules it out when the client marked it required.
        let Some(actual) = number.map(|n| n.to_string()).or(text) else { return !self.isrequired };
        let any = || wanted.split('|').any(|value| value.trim().eq_ignore_ascii_case(&actual));
        let compare = |ok: fn(i64, i64) -> bool| match (number, wanted.trim().parse()) {
            (Some(actual), Ok(limit)) => ok(actual, limit),
            _ => !self.isrequired,
        };
        match self.condition.as_deref().unwrap_or_default().to_ascii_lowercase().as_str() {
            "equals" | "equalsany" => any(),
            "notequals" => !any(),
            "lessthanequal" => compare(|actual, limit| actual <= limit),
            "greaterthanequal" => compare(|actual, limit| actual >= limit),
            _ => true,
        }
    }
}

impl DeviceProfile {
    /// Whether the file can be played untouched, with the given audio track.
    pub fn plays(&self, source: &MediaSource, audio_track: Option<i64>) -> bool {
        let find = |kind: &str| source.media_streams.iter().find(|s| s.r#type == kind);
        let video = find(Stream::VIDEO);
        let audio = source
            .media_streams
            .iter()
            .find(|s| s.r#type == Stream::AUDIO && audio_track.is_none_or(|index| s.index == index));
        let is_video = source.video_type.is_some();
        let kind = if is_video { "Video" } else { "Audio" };
        let container = containers(&source.container);
        let codec = |stream: Option<&Stream>| stream.map(|s| s.codec.clone());
        let (video_codec, audio_codec) = (codec(video), codec(audio));

        let has_profile = self.directplayprofiles.iter().any(|profile| {
            // Audio profiles name the codec in either field, or only the container.
            profile.r#type.as_deref().is_some_and(|t| t.eq_ignore_ascii_case(kind))
                && ContainerHelper::contains(profile.container.as_deref(), Some(container))
                && (!is_video || takes(profile.videocodec.as_deref(), video_codec.as_deref()))
                && takes(profile.audiocodec.as_deref(), audio_codec.as_deref())
        });
        let is_within_limits = |stream: Option<&Stream>, kind: &str| {
            let Some(stream) = stream else { return true };
            self.codecprofiles
                .iter()
                .filter(|p| p.r#type.as_deref().is_some_and(|t| t.eq_ignore_ascii_case(kind)))
                .filter(|p| takes(p.codec.as_deref(), Some(&stream.codec)))
                .filter(|p| ContainerHelper::contains(p.container.as_deref(), Some(container)))
                .filter(|p| p.applyconditions.iter().all(|c| c.is_met(source, stream)))
                .all(|p| p.conditions.iter().all(|c| c.is_met(source, stream)))
        };
        has_profile
            && is_within_limits(video, "Video")
            && is_within_limits(audio, if is_video { "VideoAudio" } else { "Audio" })
    }

    /// Conditions that apply to everything with a codec in a container, whatever else it is like.
    fn conditions<'a>(&'a self, kind: &str, codec: &str, container: &str) -> impl Iterator<Item = &'a Condition> {
        self.codecprofiles
            .iter()
            .filter(move |p| p.r#type.as_deref().is_some_and(|t| t.eq_ignore_ascii_case(kind)))
            .filter(move |p| p.applyconditions.is_empty() && takes(p.codec.as_deref(), Some(codec)))
            .filter(move |p| ContainerHelper::contains(p.container.as_deref(), Some(container)))
            .flat_map(|p| &p.conditions)
    }

    fn takes_subtitles(&self, method: &str, formats: &[&str]) -> bool {
        self.subtitleprofiles.iter().any(|profile| {
            profile.method.as_deref().is_some_and(|m| m.eq_ignore_ascii_case(method))
                && formats.iter().any(|f| ContainerHelper::contains(profile.format.as_deref(), Some(f)))
        })
    }

    /// Whether the client reads a subtitle track out of the file by itself.
    pub fn reads_embedded(&self, codec: &str) -> bool {
        let names: &[&str] = match codec {
            "subrip" | "srt" => &["subrip", "srt"],
            "hdmv_pgs_subtitle" => &["pgssub", "pgs", "hdmv_pgs_subtitle"],
            "dvd_subtitle" => &["dvdsub", "vobsub", "dvd_subtitle"],
            "dvb_subtitle" => &["dvbsub", "dvb_subtitle"],
            "webvtt" | "vtt" => &["vtt", "webvtt"],
            _ => &[codec],
        };
        self.takes_subtitles("Embed", names)
    }

    /// The text format to deliver subtitles in: WebVTT, unless the client only takes SubRip.
    pub fn subtitle_format(&self) -> &'static str {
        let takes = |formats| self.takes_subtitles("External", formats);
        if !takes(&["vtt", "webvtt"]) && takes(&["srt", "subrip"]) { "srt" } else { "vtt" }
    }
}

impl TranscodingProfile {
    fn takes(&self, output: Output, is_video: bool) -> bool {
        let is = |value: &Option<String>, wanted: &str| {
            value.as_deref().is_none_or(|value| value.is_empty() || value.eq_ignore_ascii_case(wanted))
        };
        is(&self.r#type, if is_video { "Video" } else { "Audio" })
            && is(&self.context, "Streaming")
            && is(&self.protocol, output.protocol())
            && ContainerHelper::contains(self.container.as_deref(), Some(output.containers()))
            && (!is_video || ContainerHelper::contains(self.videocodec.as_deref(), Some("h264")))
            && ContainerHelper::contains(self.audiocodec.as_deref(), Some(output.codec().as_str()))
    }
}

/// The lowest upper limit for a property.
fn at_most<'a>(conditions: impl Iterator<Item = &'a Condition>, property: &str) -> Option<i64> {
    conditions
        .filter(|c| c.condition.as_deref().is_some_and(|name| name.eq_ignore_ascii_case("LessThanEqual")))
        .filter(|c| c.property.as_deref().is_some_and(|name| name.eq_ignore_ascii_case(property)))
        .filter_map(|c| c.value.as_deref()?.trim().parse().ok())
        .filter(|limit| *limit > 0)
        .min()
}

/// What a file could be turned into for a client, in the order in which the client prefers it.
pub fn conversions(profile: Option<&DeviceProfile>, is_video: bool) -> Vec<Conversion> {
    let possible = if is_video { VIDEO_OUTPUTS } else { AUDIO_OUTPUTS };
    match profile.and_then(|p| p.transcodingprofiles.as_deref()) {
        None => possible.iter().map(|output| Conversion::new(*output, profile, None, is_video)).collect(),
        Some(wanted) => wanted
            .iter()
            .flat_map(|chosen| {
                let taken = possible.iter().filter(|output| chosen.takes(**output, is_video));
                taken.map(|output| Conversion::new(*output, profile, Some(chosen), is_video))
            })
            .collect(),
    }
}

impl Conversion {
    fn new(
        output: Output,
        profile: Option<&DeviceProfile>,
        chosen: Option<&TranscodingProfile>,
        is_video: bool,
    ) -> Self {
        let limit = |kind: &str, codec: &str, property: &str| {
            let general = profile.and_then(|p| at_most(p.conditions(kind, codec, output.containers()), property));
            let own = chosen.and_then(|p| at_most(p.conditions.iter(), property));
            general.into_iter().chain(own).min()
        };
        let video = |property| limit("Video", "h264", property).filter(|_| is_video);
        let audio = |property| limit(if is_video { "VideoAudio" } else { "Audio" }, output.codec().as_str(), property);
        let max_channels = chosen.and_then(|p| p.maxaudiochannels).filter(|max| *max > 0).map(i64::from);
        Self {
            output,
            max_channels: audio("AudioChannels").into_iter().chain(max_channels).min(),
            max_width: video("Width"),
            max_height: video("Height"),
            max_video_bitrate: video("VideoBitrate"),
            max_audio_bitrate: audio("AudioBitrate"),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn profile(value: Value) -> DeviceProfile {
        serde_json::from_value(value).unwrap()
    }

    fn source(container: &str, video: &str, audio: &str, height: i64) -> MediaSource {
        let stream = |kind, index, codec: &str| Stream {
            r#type: kind,
            index,
            codec: codec.into(),
            video_range_type: "SDR",
            ..Stream::default()
        };
        MediaSource {
            container: container.into(),
            video_type: Some("VideoFile"),
            media_streams: vec![
                Stream { height: Some(height), ..stream(Stream::VIDEO, 0, video) },
                Stream { channels: Some(6), ..stream(Stream::AUDIO, 1, audio) },
                Stream { channels: Some(2), ..stream(Stream::AUDIO, 2, "aac") },
            ],
            ..MediaSource::default()
        }
    }

    #[test]
    fn containers_and_codecs_have_to_match() {
        let apple = profile(json!({ "directplayprofiles": [
            { "container": "mp4,mov", "videocodec": "h264,hevc", "audiocodec": "aac,ac3", "type": "Video" },
            { "container": "flac,mp3", "type": "Audio" },
        ]}));
        assert!(apple.plays(&source("mp4", "h264", "ac3", 1080), None));
        assert!(apple.plays(&source("m4v", "hevc", "aac", 1080), None));
        assert!(!apple.plays(&source("mkv", "h264", "aac", 1080), None));
        assert!(!apple.plays(&source("mp4", "vp9", "aac", 1080), None));
        assert!(!apple.plays(&source("mp4", "h264", "dts", 1080), None));
        // The track that is going to be heard is the one that counts.
        assert!(apple.plays(&source("mp4", "h264", "dts", 1080), Some(2)));
        let music = MediaSource { container: "flac".into(), ..MediaSource::default() };
        assert!(apple.plays(&music, None));
        assert!(!apple.plays(&MediaSource { container: "ape".into(), ..MediaSource::default() }, None));
    }

    #[test]
    fn missing_and_negative_lists() {
        let anything = profile(json!({ "directplayprofiles": [{ "type": "Video" }] }));
        assert!(anything.plays(&source("mkv", "av1", "dts", 2160), None));
        let not_dts = profile(json!({ "directplayprofiles": [{ "type": "Video", "audiocodec": "-dts" }] }));
        assert!(!not_dts.plays(&source("mkv", "h264", "dts", 1080), None));
        assert!(not_dts.plays(&source("mkv", "h264", "ac3", 1080), None));
        assert!(!profile(json!({})).plays(&source("mp4", "h264", "aac", 480), None));
        // Files that could not be examined are given a chance.
        let unknown = MediaSource { media_streams: vec![], ..source("mkv", "", "", 0) };
        assert!(not_dts.plays(&unknown, None));
    }

    #[test]
    fn conditions_limit_codecs() {
        let limited = profile(json!({
            "directplayprofiles": [{ "type": "Video" }],
            "codecprofiles": [
                { "type": "Video", "codec": "h264", "conditions": [
                    { "condition": "LessThanEqual", "property": "Height", "value": "1080" },
                    { "condition": "EqualsAny", "property": "VideoRangeType", "value": "SDR|HLG" },
                    { "condition": "NotEquals", "property": "IsAnamorphic", "value": "true" },
                ]},
                { "type": "VideoAudio", "codec": "aac", "conditions": [
                    { "condition": "LessThanEqual", "property": "AudioChannels", "value": "2" },
                ]},
            ],
        }));
        assert!(limited.plays(&source("mkv", "h264", "ac3", 1080), None));
        assert!(!limited.plays(&source("mkv", "h264", "ac3", 2160), None));
        assert!(limited.plays(&source("mkv", "hevc", "ac3", 2160), None));
        assert!(!limited.plays(&source("mkv", "h264", "aac", 1080), None));
        assert!(limited.plays(&source("mkv", "h264", "aac", 1080), Some(2)));
        assert_eq!(conversions(Some(&limited), true)[0].max_height, Some(1080));
        assert_eq!(conversions(None, true)[0].max_height, None);
        let mut hdr = source("mkv", "h264", "ac3", 1080);
        hdr.media_streams[0].video_range_type = "HDR10";
        assert!(!limited.plays(&hdr, None));
    }

    /// Protocol, container and codec of what is made for a client.
    fn converted(profiles: Value, is_video: bool) -> Option<(&'static str, &'static str, &'static str)> {
        let profile = profile(json!({ "transcodingprofiles": profiles }));
        let output = conversions(Some(&profile), is_video).first()?.output;
        Some((output.protocol(), output.container(), output.codec().as_str()))
    }

    #[test]
    fn conversions_are_what_the_client_asked_for() {
        let video = |container: &str, video: &str, audio: &str| {
            json!([{ "type": "Video", "protocol": "hls", "context": "Streaming",
                     "container": container, "videocodec": video, "audiocodec": audio }])
        };
        for (wanted, want) in [
            (video("ts", "h264", "aac,ac3"), Some(("hls", "ts", "aac"))),
            // Swiftfin with the player of the system.
            (video("mp4", "hevc,h264", "aac,ac3,alac"), Some(("hls", "mp4", "aac"))),
            (video("ts", "h264,hevc", "mp3,ac3"), Some(("hls", "ts", "mp3"))),
            (video("mp4", "h264", "opus"), Some(("hls", "mp4", "opus"))),
            (video("ts", "hevc", "aac"), None),
            (video("ts", "h264", "ac3,eac3"), None),
            (video("mkv", "h264", "aac"), None),
            (json!([{ "type": "Video", "protocol": "http", "container": "ts", "videocodec": "h264" }]), None),
            // Files to keep are another matter, and so is music.
            (json!([{ "type": "Video", "protocol": "hls", "container": "ts", "context": "Static" }]), None),
            (json!([{ "type": "Audio", "protocol": "hls", "container": "ts", "audiocodec": "aac" }]), None),
            (json!([]), None),
            (json!([{ "type": "Video" }]), Some(("hls", "ts", "aac"))),
            // The client's order counts, once what is impossible has been left out.
            (
                json!([{ "type": "Video", "container": "webm", "protocol": "http" },
                       { "type": "Video", "container": "mp4", "protocol": "hls" },
                       { "type": "Video", "container": "ts", "protocol": "hls" }]),
                Some(("hls", "mp4", "aac")),
            ),
        ] {
            assert_eq!(converted(wanted.clone(), true), want, "{wanted}");
        }
        let music = |protocol: &str, container: &str, codec: &str| json!([{ "type": "Audio", "protocol": protocol, "container": container, "audiocodec": codec }]);
        for (wanted, want) in [
            // Jellyfin for Android TV.
            (music("hls", "ts", "aac"), Some(("hls", "ts", "aac"))),
            (music("http", "mp3", "mp3"), Some(("http", "mp3", "mp3"))),
            (music("http", "opus", "opus"), Some(("http", "ogg", "opus"))),
            (music("hls", "mp4", "flac"), Some(("hls", "mp4", "flac"))),
            (music("http", "wma", "wma"), None),
        ] {
            assert_eq!(converted(wanted.clone(), false), want, "{wanted}");
        }
        // Without a list, whatever suits most players.
        assert_eq!(conversions(None, false)[0].output.container(), "aac");
        // Everything that is on the list remains possible, if the first thing should not be.
        let both = profile(json!({ "transcodingprofiles": [
            { "type": "Audio", "protocol": "http", "container": "flac" },
            { "type": "Audio", "protocol": "http", "container": "mp3,aac" },
        ]}));
        let containers = |list: Vec<Conversion>| list.iter().map(|c| c.output.container()).collect::<Vec<_>>();
        assert_eq!(containers(conversions(Some(&both), false)), ["flac", "aac", "mp3"]);
    }

    #[test]
    fn conversions_stay_within_limits() {
        let with = |channels: Value, conditions: Value| {
            let profile = profile(json!({
                "transcodingprofiles": [{
                    "type": "Video", "protocol": "hls", "container": "ts", "audiocodec": "aac",
                    "maxaudiochannels": channels,
                    "conditions": [{ "condition": "LessThanEqual", "property": "Width", "value": "1280" }],
                }],
                "codecprofiles": [{ "type": "VideoAudio", "codec": "aac", "conditions": conditions }],
            }));
            conversions(Some(&profile), true)[0]
        };
        let mono = json!([{ "condition": "LessThanEqual", "property": "AudioChannels", "value": "1" }]);
        assert_eq!(with(json!("6"), json!([])).max_channels, Some(6));
        assert_eq!(with(json!(2), json!([])).max_channels, Some(2));
        assert_eq!(with(json!("many"), json!([])).max_channels, None);
        assert_eq!(with(json!("6"), mono).max_channels, Some(1));
        assert_eq!(with(json!("6"), json!([])).max_width, Some(1280));
    }

    #[test]
    fn subtitles_come_in_a_format_the_client_takes() {
        let of = |profiles: Value| profile(json!({ "subtitleprofiles": profiles }));
        let srt = of(json!([{ "format": "srt", "method": "External" }, { "format": "pgssub", "method": "Embed" }]));
        assert_eq!(srt.subtitle_format(), "srt");
        assert!(srt.reads_embedded("hdmv_pgs_subtitle") && !srt.reads_embedded("subrip"));
        let both =
            of(json!([{ "format": "srt,vtt", "method": "External" }, { "format": "subrip", "method": "Embed" }]));
        assert_eq!(both.subtitle_format(), "vtt");
        assert!(both.reads_embedded("subrip"));
        assert_eq!(of(json!([])).subtitle_format(), "vtt");
    }

    #[test]
    fn android_tv_video_profile_restrictions_are_enforced() {
        let hevc = |bit_depth, pixel_format: &str| MediaSource {
            container: "mkv".into(),
            video_type: Some("VideoFile"),
            media_streams: vec![
                Stream {
                    r#type: Stream::VIDEO,
                    codec: "hevc".into(),
                    bit_depth: Some(bit_depth),
                    pixel_format: Some(pixel_format.into()),
                    video_range: if bit_depth >= 10 { "HDR" } else { "SDR" },
                    video_range_type: if bit_depth >= 10 { "HDR10" } else { "SDR" },
                    ..Default::default()
                },
                Stream { r#type: Stream::AUDIO, codec: "aac".into(), index: 1, ..Default::default() },
            ],
            ..Default::default()
        };
        let android_tv = |profiles: &str| {
            profile(json!({
                "directplayprofiles": [{ "type": "Video", "container": "mkv", "videocodec": "hevc,h264", "audiocodec": "aac" }],
                "codecprofiles": [{
                    "type": "Video",
                    "codec": "hevc",
                    "conditions": [{
                        "condition": "EqualsAny",
                        "property": "VideoProfile",
                        "value": profiles,
                        "isrequired": false
                    }]
                }]
            }))
        };
        // Main-only HEVC device rejects 10-bit Main 10 HEVC, but accepts 8-bit Main HEVC.
        let main_only = android_tv("main");
        assert!(!main_only.plays(&hevc(10, "yuv420p10le"), None));
        assert!(main_only.plays(&hevc(8, "yuv420p"), None));

        // Device advertising Main + Main 10 accepts both.
        let with_main10 = android_tv("main|main 10");
        assert!(with_main10.plays(&hevc(10, "yuv420p10le"), None));
        assert!(with_main10.plays(&hevc(8, "yuv420p"), None));

        // H.264 8-bit High device rejects 10-bit High 10 H.264.
        let mut h264_10 = hevc(10, "yuv420p10le");
        h264_10.media_streams[0].codec = "h264".into();
        let h264_8_only = profile(json!({
            "directplayprofiles": [{ "type": "Video", "container": "mkv", "videocodec": "h264", "audiocodec": "aac" }],
            "codecprofiles": [{
                "type": "Video",
                "codec": "h264",
                "conditions": [{ "condition": "EqualsAny", "property": "VideoProfile", "value": "high|main|baseline", "isrequired": false }]
            }]
        }));
        assert!(!h264_8_only.plays(&h264_10, None));
        h264_10.media_streams[0].bit_depth = Some(8);
        h264_10.media_streams[0].pixel_format = Some("yuv420p".into());
        assert!(h264_8_only.plays(&h264_10, None));
    }
}
