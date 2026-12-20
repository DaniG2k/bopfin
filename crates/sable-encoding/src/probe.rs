//! Turns `ffprobe -of json -show_streams -show_format -show_chapters` output
//! into [`MediaInfo`].
//!
//! ffprobe omits fields freely and switches between strings and numbers, so
//! every value is read leniently: anything missing or malformed is `None`.

use std::{collections::BTreeMap, fmt, time::Duration};

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    extension,
    media_stream::{DoviRecord, MediaStream, SpatialFormat, StreamKind},
};

#[derive(Debug)]
pub struct ProbeError(serde_json::Error);

impl fmt::Display for ProbeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ffprobe returned malformed JSON: {}", self.0)
    }
}

impl std::error::Error for ProbeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct MediaInfo {
    /// Comma-separated container names, e.g. `mkv,webm`.
    pub container: Option<String>,
    pub duration: Option<Duration>,
    pub size: Option<u64>,
    /// Bitrate of the whole file.
    pub bitrate: Option<u64>,
    pub streams: Vec<MediaStream>,
    pub chapters: Vec<Chapter>,
    /// When the file was muxed. Never a release date.
    pub created_at: Option<DateTime<Utc>>,
    pub metadata: Metadata,
}

impl MediaInfo {
    /// The primary video stream, ignoring cover art.
    pub fn video(&self) -> Option<&MediaStream> {
        self.of_kind(StreamKind::Video).next()
    }

    pub fn of_kind(&self, kind: StreamKind) -> impl Iterator<Item = &MediaStream> {
        self.streams.iter().filter(move |s| s.kind == kind)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Chapter {
    pub start: Duration,
    pub title: Option<String>,
}

/// Descriptive tags embedded in the container.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Metadata {
    pub title: Option<String>,
    pub sort_title: Option<String>,
    pub overview: Option<String>,
    pub album: Option<String>,
    pub artists: Vec<String>,
    pub genres: Vec<String>,
    pub people: Vec<Person>,
    pub release_date: Option<NaiveDate>,
    pub year: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PersonKind {
    Composer,
    Lyricist,
    Performer,
    Arranger,
    Mixer,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub name: String,
    pub kind: PersonKind,
    pub role: Option<String>,
}

/// Normalizes ffprobe JSON. `path` only refines the container name.
pub fn normalize(json: &str, path: &str) -> Result<MediaInfo, ProbeError> {
    let root: Value = serde_json::from_str(json).map_err(ProbeError)?;
    let format = &root["format"];
    let mut streams: Vec<MediaStream> = list(&root, "streams")
        .iter()
        .enumerate()
        .map(stream)
        .collect();

    // HDR10+ is per-frame metadata, only visible with `-show_frames`.
    for frame in list(&root, "frames").iter().filter(|f| has_hdr10_plus(f)) {
        let index = int(frame, "stream_index");
        if let Some(s) = streams
            .iter_mut()
            .find(|s| Some(i64::from(s.index)) == index)
        {
            s.hdr10_plus = true;
        }
    }

    let bitrate = positive(format, "bit_rate");
    infer_video_bitrate(&mut streams, bitrate);

    let tags = Tags::of(format);
    Ok(MediaInfo {
        container: text(format, "format_name").map(|names| container(&names, path, &streams)),
        duration: seconds(format, "duration"),
        size: positive(format, "size"),
        bitrate,
        streams,
        chapters: list(&root, "chapters").iter().filter_map(chapter).collect(),
        created_at: tags
            .get(&["creation_time"])
            .and_then(|t| DateTime::parse_from_rfc3339(t).ok())
            .map(|t| t.to_utc()),
        metadata: metadata(&tags),
    })
}

// ---------------------------------------------------------------- containers

/// ffprobe reports every Matroska file as `matroska,webm`. Claiming `webm` is
/// only safe when each stream is one a WebM player must support.
fn container(names: &str, path: &str, streams: &[MediaStream]) -> String {
    let ext = extension(path).unwrap_or_default().to_ascii_lowercase();
    let names = names.to_ascii_lowercase();
    if names.split(',').any(|n| n == "matroska") {
        let webm = !streams.is_empty()
            && streams.iter().all(|s| {
                matches!(
                    s.codec.as_deref(),
                    Some("vp8" | "vp9" | "av1" | "vorbis" | "opus" | "webvtt")
                )
            });
        return if webm { "mkv,webm" } else { "mkv" }.into();
    }
    match names.as_str() {
        "mpegts" => "ts".into(),
        // Ogg with non-Xiph codecs; the extension is the only marker.
        "ogg" if ext == "ogm" => "ogm".into(),
        _ => names,
    }
}

// ------------------------------------------------------------------- streams

fn stream((position, raw): (usize, &Value)) -> MediaStream {
    let tags = Tags::of(raw);
    let flag = |name: &str| int(&raw["disposition"], name) == Some(1);
    let codec = text(raw, "codec_name");
    let profile = text(raw, "profile").filter(|p| p != "unknown");
    let channels = positive(raw, "channels").and_then(|c| u32::try_from(c).ok());

    let kind = match raw["codec_type"].as_str() {
        Some("video") if is_still(codec.as_deref(), raw, &tags, flag("attached_pic")) => {
            StreamKind::EmbeddedImage
        }
        Some("video") => StreamKind::Video,
        Some("audio") => StreamKind::Audio,
        Some("subtitle") => StreamKind::Subtitle,
        _ => StreamKind::Data,
    };

    let mut s = MediaStream {
        index: int(raw, "index")
            .and_then(|i| u32::try_from(i).ok())
            .unwrap_or(position as u32),
        kind,
        codec_tag: text(raw, "codec_tag_string").filter(|t| !t.starts_with('[')),
        mime_codec: text(raw, "mime_codec_string"),
        level: small(raw, "level"),
        bitrate: positive(raw, "bit_rate").or_else(|| tagged_bitrate(&tags)),
        time_base: text(raw, "time_base"),
        codec_time_base: text(raw, "codec_time_base"),
        title: tags
            .get(&["title", "name"])
            .or_else(|| handler_title(&tags))
            .map(Into::into),
        language: tags.get(&["language"]).map(Into::into),
        is_default: flag("default"),
        is_forced: flag("forced"),
        is_original: flag("original"),
        is_hearing_impaired: flag("hearing_impaired"),
        ..Default::default()
    };

    match kind {
        StreamKind::Video => video_fields(&mut s, raw),
        StreamKind::EmbeddedImage => {
            video_fields(&mut s, raw);
            // One frame over a near-zero duration is a meaningless rate.
            s.bitrate = None;
        }
        StreamKind::Audio => {
            s.channels = channels;
            s.channel_layout = text(raw, "channel_layout");
            s.sample_rate = small(raw, "sample_rate");
            s.bit_depth =
                small(raw, "bits_per_raw_sample").or_else(|| small(raw, "bits_per_sample"));
            s.bitrate = s.bitrate.or_else(|| {
                estimated_audio_bitrate(codec.as_deref()?, profile.as_deref(), channels)
            });
            s.spatial_format = match profile.as_deref() {
                Some(p) if p.contains("Atmos") => SpatialFormat::DolbyAtmos,
                Some(p) if p.contains("DTS:X") => SpatialFormat::DtsX,
                _ => SpatialFormat::None,
            };
        }
        StreamKind::Subtitle | StreamKind::Data => {}
    }

    s.codec = codec.map(|codec| match codec.as_str() {
        "dvd_subtitle" => "DVDSUB".into(),
        "dvb_subtitle" => "DVBSUB".into(),
        "hdmv_pgs_subtitle" => "PGSSUB".into(),
        _ => codec,
    });
    s.profile = profile;
    s
}

fn video_fields(s: &mut MediaStream, raw: &Value) {
    s.width = small(raw, "width");
    s.height = small(raw, "height");
    s.pixel_format = text(raw, "pix_fmt");
    s.bit_depth =
        small(raw, "bits_per_raw_sample").or_else(|| pixel_bit_depth(s.pixel_format.as_deref()?));
    s.ref_frames = small(raw, "refs");
    s.average_frame_rate = text(raw, "avg_frame_rate").and_then(|r| frame_rate(&r));
    s.real_frame_rate = text(raw, "r_frame_rate").and_then(|r| frame_rate(&r));
    s.is_interlaced = matches!(raw["field_order"].as_str(), Some("tt" | "bb" | "tb" | "bt"));
    s.is_avc = text(raw, "is_avc").and_then(|v| match v.as_str() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    });
    s.nal_length_size = text(raw, "nal_length_size");
    s.color_space = text(raw, "color_space");
    s.color_transfer = text(raw, "color_transfer");
    s.color_primaries = text(raw, "color_primaries");
    s.hdr10_plus = has_hdr10_plus(raw);

    let sar = text(raw, "sample_aspect_ratio");
    s.is_anamorphic =
        sar.as_deref().and_then(ratio).is_some() && !is_near_square_pixel_sar(sar.as_deref());
    s.aspect_ratio = aspect_ratio(
        s.width,
        s.height,
        sar.as_deref(),
        text(raw, "display_aspect_ratio"),
    );

    for data in list(raw, "side_data_list") {
        s.rotation = s
            .rotation
            .or_else(|| int(data, "rotation").and_then(|r| i32::try_from(r).ok()));
        if int(data, "dv_profile").is_some() {
            let byte = |key: &str| {
                int(data, key)
                    .and_then(|v| u8::try_from(v).ok())
                    .unwrap_or(0)
            };
            s.dovi = Some(DoviRecord {
                version_major: byte("dv_version_major"),
                version_minor: byte("dv_version_minor"),
                profile: byte("dv_profile"),
                level: byte("dv_level"),
                rpu_present: byte("rpu_present_flag") == 1,
                el_present: byte("el_present_flag") == 1,
                bl_present: byte("bl_present_flag") == 1,
                bl_compatibility_id: byte("dv_bl_signal_compatibility_id"),
            });
        }
    }
}

/// Cover art. Some muxers drop the `attached_pic` flag, leaving a lone frame.
fn is_still(codec: Option<&str>, raw: &Value, tags: &Tags, attached: bool) -> bool {
    let picture = matches!(codec, Some("mjpeg" | "png" | "bmp" | "gif" | "webp"));
    let frames = int(raw, "nb_frames").or_else(|| tags.get(&["number_of_frames"])?.parse().ok());
    attached || (picture && frames == Some(1))
}

/// MP4 keeps track names in `handler_name`, which muxers fill with boilerplate.
fn handler_title(tags: &Tags) -> Option<&str> {
    tags.get(&["handler_name"])
        .map(|name| name.trim_matches(char::is_control))
        .filter(|name| {
            let name = name.to_ascii_lowercase();
            !name.is_empty()
                && !name.ends_with("handler")
                && !name.contains("gpac")
                && !name.contains("media handler")
        })
}

fn has_hdr10_plus(raw: &Value) -> bool {
    list(raw, "side_data_list")
        .iter()
        .filter_map(|d| d["side_data_type"].as_str())
        .any(|kind| kind.contains("SMPTE2094-40"))
}

fn pixel_bit_depth(format: &str) -> Option<u32> {
    if format.starts_with("p010") || format.starts_with("p210") {
        return Some(10);
    }
    let format = format.trim_end_matches("le").trim_end_matches("be");
    match format.rsplit_once('p') {
        Some((_, depth)) if !depth.is_empty() => depth.parse().ok(),
        _ if format.starts_with("yuv") || format.starts_with("nv") => Some(8),
        _ => None,
    }
}

// ------------------------------------------------------------------- numbers

/// Parses `num/den`. `0/0`, ffprobe's "unknown", is `None`.
pub fn frame_rate(value: &str) -> Option<f32> {
    let (num, den) = value.split_once('/')?;
    let rate = num.trim().parse::<f64>().ok()? / den.trim().parse::<f64>().ok()?;
    (rate.is_finite() && rate > 0.0).then_some(rate as f32)
}

/// Whether a sample aspect ratio is 1:1 bar encoder rounding. Anything within
/// 1% is, while the mildest real anamorphic ratio (16:15) is nearly 7% off.
pub fn is_near_square_pixel_sar(sar: Option<&str>) -> bool {
    sar.and_then(ratio).is_some_and(|r| (r - 1.0).abs() <= 0.01)
}

fn ratio(value: &str) -> Option<f64> {
    let (w, h) = value.split_once(':')?;
    let (w, h): (f64, f64) = (w.parse().ok()?, h.parse().ok()?);
    (w > 0.0 && h > 0.0).then_some(w / h)
}

const ASPECT_RATIOS: &[(&str, f64)] = &[
    ("1:1", 1.0),
    ("5:4", 1.25),
    ("4:3", 4.0 / 3.0),
    ("3:2", 1.5),
    ("1.66:1", 1.66),
    ("16:9", 16.0 / 9.0),
    ("1.85:1", 1.85),
    ("2.00:1", 2.0),
    ("2.20:1", 2.2),
    ("2.35:1", 2.35),
    ("2.40:1", 2.4),
];

/// Snaps the display aspect ratio to a familiar one when within 1%.
fn aspect_ratio(
    width: Option<u32>,
    height: Option<u32>,
    sar: Option<&str>,
    dar: Option<String>,
) -> Option<String> {
    let from_frame = || {
        let (width, height) = (f64::from(width?), f64::from(height?));
        Some(width / height * sar.and_then(ratio).unwrap_or(1.0))
    };
    let Some(actual) = dar.as_deref().and_then(ratio).or_else(from_frame) else {
        return dar;
    };
    let (name, nearest) = ASPECT_RATIOS
        .iter()
        .min_by(|a, b| (a.1 - actual).abs().total_cmp(&(b.1 - actual).abs()))
        .expect("table is not empty");
    if (actual / nearest - 1.0).abs() <= 0.01 {
        return Some((*name).into());
    }
    dar.filter(|d| ratio(d).is_some())
        .or_else(|| Some(format!("{actual:.2}:1")))
}

// ------------------------------------------------------------------ bitrates

/// Matroska statistics tags, as written by mkvmerge.
fn tagged_bitrate(tags: &Tags) -> Option<u64> {
    let direct = tags
        .get(&["bps"])
        .and_then(|b| b.parse().ok())
        .filter(|b| *b > 0);
    direct.or_else(|| {
        let bytes: f64 = tags.get(&["number_of_bytes"])?.parse().ok()?;
        let seconds = clock(tags.get(&["duration"])?)?;
        let rate = bytes * 8.0 / seconds;
        (rate.is_finite() && rate >= 1.0).then_some(rate as u64)
    })
}

/// `HH:MM:SS.fffffffff` to seconds.
fn clock(value: &str) -> Option<f64> {
    let mut total = 0.0;
    for part in value.split(':') {
        total = total * 60.0 + part.trim().parse::<f64>().ok()?;
    }
    Some(total)
}

/// Typical bitrate for a codec, for streams that do not declare one.
pub fn estimated_audio_bitrate(
    codec: &str,
    profile: Option<&str>,
    channels: Option<u32>,
) -> Option<u64> {
    let channels = u64::from(channels.filter(|c| *c > 0)?);
    let by_layout = |stereo, surround| Some(if channels <= 2 { stereo } else { surround });
    match codec.to_ascii_lowercase().as_str() {
        "aac" | "mp2" | "mp3" | "vorbis" | "wmav1" | "wmav2" | "wmapro" => {
            by_layout(192_000, 320_000)
        }
        "opus" => by_layout(128_000, 320_000),
        "ac3" | "eac3" => by_layout(192_000, 640_000),
        // Only Master Audio is lossless; everything else tops out at the core rate.
        "dts" if profile.is_some_and(|p| p.contains("HD MA")) => Some(700_000 * channels),
        "dts" => by_layout(768_000, 1_509_000),
        "truehd" | "mlp" => Some(700_000 * channels),
        "flac" | "alac" => Some(480_000 * channels),
        _ => None,
    }
}

/// Fills in a missing video bitrate with what the other streams leave over.
/// Skipped when any audio is unaccounted for, since video would absorb it.
fn infer_video_bitrate(streams: &mut [MediaStream], total: Option<u64>) {
    let Some(total) = total else { return };
    let videos = streams
        .iter()
        .filter(|s| s.kind == StreamKind::Video)
        .count();
    if videos != 1
        || streams
            .iter()
            .any(|s| s.kind == StreamKind::Audio && s.bitrate.is_none())
    {
        return;
    }
    let others: u64 = streams
        .iter()
        .filter(|s| s.kind != StreamKind::Video)
        .filter_map(|s| s.bitrate)
        .sum();
    if let Some(video) = streams
        .iter_mut()
        .find(|s| s.kind == StreamKind::Video && s.bitrate.is_none())
    {
        video.bitrate = total.checked_sub(others).filter(|rate| *rate > 0);
    }
}

// ------------------------------------------------------------------ metadata

fn metadata(tags: &Tags) -> Metadata {
    let owned = |keys: &[&str]| tags.get(keys).map(String::from);
    // The first release matters more than the date of this pressing.
    let date = [
        "originaldate",
        "date_released",
        "date",
        "originalyear",
        "year",
    ]
    .iter()
    .find_map(|key| tags.get(&[key]).and_then(date));
    let artists = split(tags.get(&["artists", "artist", "album_artist"]));

    let mut people = Vec::new();
    for (key, kind) in [
        ("composer", PersonKind::Composer),
        ("lyricist", PersonKind::Lyricist),
        ("performer", PersonKind::Performer),
        ("arranger", PersonKind::Arranger),
        ("mixer", PersonKind::Mixer),
    ] {
        for entry in split(tags.get(&[key])) {
            let (name, role) = match entry.split_once('(') {
                Some((name, role)) => {
                    let role = role.trim_end();
                    (
                        name.trim().to_string(),
                        Some(title_case(role.strip_suffix(')').unwrap_or(role))),
                    )
                }
                None => (entry, None),
            };
            // A bare performer repeats the track artist.
            if !name.is_empty()
                && !(kind == PersonKind::Performer && role.is_none() && artists.contains(&name))
            {
                people.push(Person { name, kind, role });
            }
        }
    }

    Metadata {
        title: owned(&["title"]),
        sort_title: owned(&["titlesort", "title-sort", "sort_name"]),
        overview: owned(&["synopsis", "overview", "description"]),
        album: owned(&["album"]),
        artists,
        genres: split(tags.get(&["genre"])),
        people,
        release_date: date,
        year: date.map(|d| d.year()),
    }
}

fn split(value: Option<&str>) -> Vec<String> {
    let mut items: Vec<String> = Vec::new();
    for item in value
        .unwrap_or_default()
        .split(';')
        .map(str::trim)
        .filter(|i| !i.is_empty())
    {
        if !items.iter().any(|seen| seen == item) {
            items.push(item.into());
        }
    }
    items
}

/// Accepts `YYYY`, `YYYY-MM`, `YYYY-MM-DD` and full timestamps.
fn date(value: &str) -> Option<NaiveDate> {
    let day = value.split(['T', ' ']).next()?;
    let mut parts = day.split(['-', '/', '.']).map(|p| p.parse::<u32>().ok());
    let year = parts.next()??;
    let month = parts.next().unwrap_or(Some(1))?;
    let day = parts.next().unwrap_or(Some(1))?;
    (1000..=9999)
        .contains(&year)
        .then(|| NaiveDate::from_ymd_opt(year as i32, month, day))?
}

fn title_case(text: &str) -> String {
    let mut start = true;
    text.chars()
        .map(|c| {
            let out = if start { c.to_ascii_uppercase() } else { c };
            start = c.is_whitespace();
            out
        })
        .collect()
}

fn chapter(raw: &Value) -> Option<Chapter> {
    Some(Chapter {
        start: seconds(raw, "start_time")?,
        title: Tags::of(raw).get(&["title"]).map(Into::into),
    })
}

/// Container tags with lowercase keys. mkvmerge appends a language to some
/// keys (`BPS-eng`, `TITLE-eng`), so lookups also accept that suffix.
struct Tags(BTreeMap<String, String>);

impl Tags {
    fn of(raw: &Value) -> Self {
        let pairs = raw["tags"].as_object().into_iter().flatten();
        Self(
            pairs
                .filter_map(|(key, value)| Some((key.to_ascii_lowercase(), scalar(value)?)))
                .collect(),
        )
    }

    /// The first non-empty value among `keys`, in order of preference.
    fn get(&self, keys: &[&str]) -> Option<&str> {
        keys.iter()
            .find_map(|key| {
                self.0.get(*key).or_else(|| {
                    self.0.iter().find_map(|(name, value)| {
                        let language = name.strip_prefix(key)?.strip_prefix('-')?;
                        (language.len() == 3).then_some(value)
                    })
                })
            })
            .map(String::as_str)
    }
}

// ---------------------------------------------------------------- raw access

/// A trimmed string for any scalar; empty strings count as missing.
fn scalar(value: &Value) -> Option<String> {
    let text = match value {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => return None,
    };
    (!text.is_empty()).then_some(text)
}

fn text(raw: &Value, key: &str) -> Option<String> {
    scalar(&raw[key])
}

fn int(raw: &Value, key: &str) -> Option<i64> {
    raw[key].as_i64().or_else(|| text(raw, key)?.parse().ok())
}

fn positive(raw: &Value, key: &str) -> Option<u64> {
    int(raw, key)
        .and_then(|v| u64::try_from(v).ok())
        .filter(|v| *v > 0)
}

fn small(raw: &Value, key: &str) -> Option<u32> {
    positive(raw, key).and_then(|v| u32::try_from(v).ok())
}

fn seconds(raw: &Value, key: &str) -> Option<Duration> {
    Duration::try_from_secs_f64(text(raw, key)?.parse().ok()?).ok()
}

fn list<'a>(raw: &'a Value, key: &str) -> &'a [Value] {
    raw[key].as_array().map_or(&[], Vec::as_slice)
}
