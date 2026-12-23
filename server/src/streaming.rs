//! Direct play with HTTP ranges (RFC 9110) and on-the-fly audio transcoding.

use std::{
    io::SeekFrom,
    path::Path,
    process::Stdio,
    sync::{Arc, LazyLock},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::Context;
use axum::{
    body::Body,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use futures_util::StreamExt;
use regex::Regex;
use sable_core_ext::range::{RangeError, parse_byte_range};
use sable_encoding::mime_types::mime_type_or_default;
use tokio::{
    fs::File,
    io::{AsyncReadExt, AsyncSeekExt},
    sync::Semaphore,
};
use tokio_util::io::ReaderStream;

use crate::{
    error::{ApiError, ApiResult},
    ffmpeg::{BASE_ARGS, Ffmpeg, input_args},
    parser,
};

const CHUNK: usize = 256 * 1024;

/// Content type of a media file, from its extension.
pub fn mime_for(path: &Path) -> &'static str {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    match parser::split_ext(&name).1.as_str() {
        // Browsers refuse `video/x-m4v`, although the container is plain MP4.
        "m4v" => "video/mp4",
        "alac" => "audio/mp4",
        _ => mime_type_or_default(&name),
    }
}

#[derive(Debug, PartialEq)]
enum Range {
    /// No usable range: send everything.
    Full,
    /// Inclusive byte positions.
    Part(u64, u64),
    Unsatisfiable,
}

/// Malformed and multi-part ranges are ignored, as the RFC allows.
fn parse_range(value: &str, len: u64) -> Range {
    // Positions may have any number of digits. Those that do not fit into 64 bits are far
    // past the end of every file, and so is this stand-in.
    static HUGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d{20,}").expect("valid pattern"));
    match parse_byte_range(&HUGE.replace_all(value, "9999999999999999999"), len) {
        Ok(range) => Range::Part(range.start, range.end),
        Err(RangeError::Unsatisfiable { .. }) => Range::Unsatisfiable,
        Err(RangeError::MalformedHeader | RangeError::MultipleRangesNotSupported) => Range::Full,
    }
}

/// Streams a file, honouring `Range`, `If-Range`, `If-None-Match` and
/// `If-Modified-Since`.
pub async fn serve_file(path: &Path, mime: &str, cache: &'static str, headers: &HeaderMap) -> ApiResult<Response> {
    serve_open(open(path).await?, mime, cache, None, headers).await
}

/// Opens a file for [`serve_open`]; a missing one is a 404.
pub async fn open(path: &Path) -> ApiResult<File> {
    match File::open(path).await {
        Ok(file) => Ok(file),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Err(ApiError::not_found("File")),
        Err(err) => Err(err.into()),
    }
}

/// Like [`serve_file`], for a file that is already open, wherever its cursor is. `etag`
/// replaces the one made of size and modification time, for files named by their content.
pub async fn serve_open(
    mut file: File,
    mime: &str,
    cache: &'static str,
    etag: Option<String>,
    headers: &HeaderMap,
) -> ApiResult<Response> {
    let meta = file.metadata().await?;
    if !meta.is_file() {
        return Err(ApiError::not_found("File"));
    }
    let len = meta.len();
    let modified = meta.modified().unwrap_or(UNIX_EPOCH);
    let nanos = modified.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let etag = etag.unwrap_or_else(|| format!("\"{len:x}-{nanos:x}\""));
    let last_modified = httpdate::fmt_http_date(modified.max(UNIX_EPOCH));

    let mut response = Response::builder()
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::ETAG, &etag)
        .header(header::LAST_MODIFIED, &last_modified)
        .header(header::CACHE_CONTROL, cache);
    if is_unmodified(headers, &etag, modified) {
        return Ok(response.status(StatusCode::NOT_MODIFIED).body(Body::empty())?);
    }

    let text = |name| headers.get(name).and_then(|v: &HeaderValue| v.to_str().ok());
    // A range only applies if the client's partial copy is still current.
    let current = text(header::IF_RANGE).is_none_or(|v| v == etag || v == last_modified);
    let range = match text(header::RANGE).filter(|_| current) {
        Some(value) => parse_range(value, len),
        None => Range::Full,
    };
    let (start, count) = match range {
        Range::Full => (0, len),
        Range::Part(start, end) => {
            response = response
                .status(StatusCode::PARTIAL_CONTENT)
                .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}"));
            (start, end - start + 1)
        }
        Range::Unsatisfiable => {
            let error =
                ApiError::new(StatusCode::RANGE_NOT_SATISFIABLE, "range_not_satisfiable", "Range not satisfiable");
            let mut response = error.into_response();
            response.headers_mut().insert(header::CONTENT_RANGE, HeaderValue::from_str(&format!("bytes */{len}"))?);
            return Ok(response);
        }
    };
    file.seek(SeekFrom::Start(start)).await?;
    let body = Body::from_stream(ReaderStream::with_capacity(file.take(count), CHUNK));
    Ok(response.header(header::CONTENT_TYPE, mime).header(header::CONTENT_LENGTH, count).body(body)?)
}

fn is_unmodified(headers: &HeaderMap, etag: &str, modified: SystemTime) -> bool {
    if let Some(tags) = headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) {
        return tags.split(',').map(|t| t.trim().trim_start_matches("W/")).any(|t| t == "*" || t == etag);
    }
    let since = headers.get(header::IF_MODIFIED_SINCE).and_then(|v| v.to_str().ok());
    since.and_then(|v| httpdate::parse_http_date(v).ok()).is_some_and(|since| {
        // HTTP dates have no sub-second precision.
        let secs = |t: SystemTime| t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        secs(modified) <= secs(since)
    })
}

/// What sound can be encoded with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioCodec {
    Aac,
    Mp3,
    Opus,
    Flac,
}

impl AudioCodec {
    const ALL: [Self; 4] = [Self::Aac, Self::Mp3, Self::Opus, Self::Flac];

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|codec| codec.as_str().eq_ignore_ascii_case(name))
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Aac => "aac",
            Self::Mp3 => "mp3",
            Self::Opus => "opus",
            Self::Flac => "flac",
        }
    }

    /// Whether FFmpeg was built with an encoder. Those for AAC and FLAC are part of FFmpeg.
    pub fn is_available(self, ffmpeg: &Ffmpeg) -> bool {
        match self {
            Self::Aac | Self::Flac => true,
            Self::Mp3 | Self::Opus => ffmpeg.has_encoder(self.encoder()),
        }
    }

    fn encoder(self) -> &'static str {
        match self {
            Self::Aac => "aac",
            Self::Mp3 => "libmp3lame",
            Self::Opus => "libopus",
            Self::Flac => "flac",
        }
    }

    /// The sample rate to encode with, given what a client would like.
    pub fn sample_rate(self, wanted: Option<u32>) -> u32 {
        let rates: &[u32] = match self {
            Self::Aac | Self::Flac => &[32_000, 44_100, 48_000, 88_200, 96_000],
            Self::Mp3 => &[32_000, 44_100, 48_000],
            Self::Opus => &[48_000],
        };
        wanted.filter(|rate| rates.contains(rate)).unwrap_or(48_000)
    }
}

/// What a music player can take, as far as it says.
#[derive(Clone, Copy, Debug, Default)]
pub struct AudioLimits {
    pub total_kbps: Option<u64>,
    pub audio_kbps: Option<u64>,
    pub channels: Option<u32>,
    pub sample_rate: Option<u32>,
}

/// What to encode sound to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioTarget {
    pub codec: AudioCodec,
    /// Of no use to FLAC, which takes what it needs.
    pub kbps: u32,
    pub channels: u32,
    pub sample_rate: u32,
}

impl AudioTarget {
    pub const MIN_KBPS: u32 = 32;
    pub const MAX_KBPS: u32 = 320;
    pub const DEFAULT_KBPS: u32 = 192;
    /// Of MPEG-TS, which adds the most.
    const OVERHEAD_PERCENT: u64 = 13;

    pub fn stereo(codec: AudioCodec, kbps: u32) -> Self {
        Self { codec, kbps, channels: 2, sample_rate: codec.sample_rate(None) }
    }

    /// The best that stays within some limits, for sound without a picture. `total_kbps`
    /// includes the container. `None` if nothing does.
    pub fn within(limits: &AudioLimits, codec: AudioCodec) -> Option<Self> {
        let channels = limits.channels.map_or(2, |max| max.clamp(1, 2));
        let total = limits.total_kbps.map(|total| total * 100 / (100 + Self::OVERHEAD_PERCENT));
        let max_kbps = total.into_iter().chain(limits.audio_kbps).min();
        let kbps = max_kbps.unwrap_or(Self::DEFAULT_KBPS.into()).min((Self::MAX_KBPS.min(256 * channels)).into());
        let kbps = u32::try_from(kbps).ok().filter(|kbps| *kbps >= Self::MIN_KBPS)?;
        let target = Self { codec, kbps, channels, sample_rate: codec.sample_rate(limits.sample_rate) };
        // The bitrate of FLAC depends on the music.
        let is_small_enough = max_kbps.is_none_or(|max| u64::from(target.max_kbps()) <= max);
        is_small_enough.then_some(target)
    }

    /// Bits per second at most, with everything the container adds.
    pub fn bandwidth(&self) -> u64 {
        (u64::from(self.max_kbps()) * (100 + Self::OVERHEAD_PERCENT)).div_ceil(100) * 1000
    }

    pub fn args(&self) -> Vec<String> {
        let mut args = vec!["-c:a".to_owned(), self.codec.encoder().to_owned()];
        if self.codec == AudioCodec::Opus {
            // Hard CBR keeps segment sizes strictly within the advertised HLS bandwidth.
            args.extend(["-vbr", "off"].map(str::to_owned));
        }
        if self.codec != AudioCodec::Flac {
            args.extend(["-b:a".to_owned(), format!("{}k", self.kbps)]);
        }
        args.extend(["-ac".to_owned(), self.channels.to_string(), "-ar".to_owned(), self.sample_rate.to_string()]);
        args
    }

    /// The most that the sound alone can take: for FLAC, as much as without any compression.
    pub fn max_kbps(&self) -> u32 {
        if self.codec == AudioCodec::Flac { self.sample_rate * self.channels * 24 / 1000 } else { self.kbps }
    }
}

/// A file format for converted music that can be played while it is being made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioContainer {
    Adts,
    Mp3,
    Ogg,
    Webm,
    Mp4,
    Flac,
    MpegTs,
}

impl AudioContainer {
    /// Beginning with the ones that suit most players.
    pub const ALL: [Self; 7] = [Self::Adts, Self::Mp3, Self::Ogg, Self::Flac, Self::Mp4, Self::MpegTs, Self::Webm];

    /// Names under which clients ask for it, separated by commas.
    pub fn names(self) -> &'static str {
        match self {
            Self::Adts => "aac,adts",
            Self::Mp3 => "mp3",
            Self::Ogg => "ogg,opus,oga",
            Self::Webm => "webm,webma",
            Self::Mp4 => "mp4,m4a,m4b",
            Self::Flac => "flac",
            Self::MpegTs => "ts,mpegts",
        }
    }

    /// What it can contain. The first one is what it is usually expected to.
    pub fn codecs(self) -> &'static [AudioCodec] {
        match self {
            Self::Adts => &[AudioCodec::Aac],
            Self::Mp3 => &[AudioCodec::Mp3],
            Self::Ogg | Self::Webm => &[AudioCodec::Opus],
            Self::Mp4 => &[AudioCodec::Aac, AudioCodec::Opus, AudioCodec::Flac],
            Self::Flac => &[AudioCodec::Flac],
            Self::MpegTs => &[AudioCodec::Aac, AudioCodec::Mp3],
        }
    }

    pub fn mime(self) -> &'static str {
        match self {
            Self::Adts => "audio/aac",
            Self::Mp3 => "audio/mpeg",
            Self::Ogg => "audio/ogg; codecs=opus",
            Self::Webm => "audio/webm; codecs=opus",
            Self::Mp4 => "audio/mp4",
            Self::Flac => "audio/flac",
            Self::MpegTs => "video/mp2t",
        }
    }

    fn args(self) -> &'static [&'static str] {
        match self {
            Self::Adts => &["-f", "adts"],
            Self::Mp3 => &["-f", "mp3"],
            Self::Ogg => &["-f", "ogg"],
            Self::Webm => &["-f", "webm"],
            // The index of an ordinary MP4 file comes last, or needs a file to go back in.
            Self::Mp4 => &["-movflags", "empty_moov+default_base_moof", "-frag_duration", "1000000", "-f", "mp4"],
            Self::Flac => &["-f", "flac"],
            Self::MpegTs => &["-f", "mpegts"],
        }
    }
}

/// Pipes a track through FFmpeg. The process dies as soon as the client disconnects.
pub async fn transcode_audio(
    ffmpeg: &Ffmpeg,
    slots: &Arc<Semaphore>,
    path: &Path,
    container: AudioContainer,
    target: AudioTarget,
) -> ApiResult<Response> {
    if !ffmpeg.available {
        return Err(ApiError::ffmpeg_missing());
    }
    let slot = slots
        .clone()
        .try_acquire_owned()
        .map_err(|_| ApiError::unavailable("transcode_limit", "Too many audio streams are being converted"))?;
    let mut child = tokio::process::Command::new(&ffmpeg.ffmpeg)
        .args(BASE_ARGS)
        .args(input_args(path))
        .args(["-map", "0:a:0", "-vn", "-sn", "-dn"])
        .args(target.args())
        .args(container.args())
        .arg("pipe:1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()?;
    let stdout = child.stdout.take().context("ffmpeg stdout")?;
    let mut stream = ReaderStream::with_capacity(stdout, 32 * 1024);
    // Waiting for the first bytes turns an undecodable file into a proper error.
    let Some(first) = stream.next().await else {
        return Err(ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "transcode_failed",
            "This track could not be converted",
        ));
    };
    let rest = stream.map(move |chunk| {
        // Owned by the stream, so that both live exactly as long as the response.
        let _ = (&child, &slot);
        chunk
    });
    let body = Body::from_stream(futures_util::stream::iter([first]).chain(rest));
    let headers = [
        (header::CONTENT_TYPE, container.mime()),
        (header::CACHE_CONTROL, "no-store"),
        (header::ACCEPT_RANGES, "none"),
    ];
    Ok((headers, body).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_media_file_has_a_content_type() {
        for (name, want) in [
            ("a.mp4", "video/mp4"),
            ("a.M4V", "video/mp4"),
            ("a.mkv", "video/x-matroska"),
            ("a.avi", "video/x-msvideo"),
            ("Ranma ½ (1992).ogm", "video/ogg"),
            ("a.mp3", "audio/mpeg"),
            ("a.flac", "audio/flac"),
            ("a.m4a", "audio/mp4"),
            ("a.alac", "audio/mp4"),
            ("a.opus", "audio/ogg"),
            ("a.wav", "audio/wav"),
        ] {
            assert_eq!(mime_for(Path::new(name)), want, "{name}");
        }
        for ext in parser::VIDEO_EXTENSIONS.iter().chain(parser::AUDIO_EXTENSIONS) {
            let mime = mime_for(Path::new(&format!("a.{ext}")));
            assert!(mime.starts_with("video/") || mime.starts_with("audio/"), "{ext}: {mime}");
        }
        assert_eq!(mime_for(Path::new("noext")), "application/octet-stream");
    }

    #[test]
    fn sound_stays_within_limits() {
        let of = |codec, total_kbps, audio_kbps| {
            AudioTarget::within(&AudioLimits { total_kbps, audio_kbps, ..AudioLimits::default() }, codec)
        };
        let kbps = |total, own| of(AudioCodec::Aac, total, own).map(|target| target.kbps);
        for (total, own, want) in [
            (None, None, Some(192)),
            (Some(140_000), None, Some(320)),
            (Some(140_000), Some(128), Some(128)),
            (Some(64), None, Some(56)),
            (None, Some(64), Some(64)),
            (None, Some(1), None),
            (Some(0), None, None),
        ] {
            assert_eq!(kbps(total, own), want, "{total:?} {own:?}");
        }
        for total in 37..400 {
            assert!(of(AudioCodec::Opus, Some(total), None).unwrap().bandwidth() <= total * 1000, "{total}");
        }
        // Nobody knows beforehand how large FLAC gets, except that it is not that large.
        assert_eq!(of(AudioCodec::Flac, None, Some(1000)), None);
        let flac = of(AudioCodec::Flac, Some(5000), None).unwrap();
        assert!(!flac.args().contains(&"-b:a".to_owned()) && flac.bandwidth() > 2_304_000);

        let limits = AudioLimits { channels: Some(1), sample_rate: Some(44_100), ..AudioLimits::default() };
        let rate = |codec| AudioTarget::within(&limits, codec).unwrap().sample_rate;
        assert_eq!((rate(AudioCodec::Aac), rate(AudioCodec::Opus)), (44_100, 48_000));
        assert_eq!(AudioTarget::within(&limits, AudioCodec::Aac).unwrap().channels, 1);
        assert_eq!(AudioCodec::Mp3.sample_rate(Some(12)), 48_000);
    }

    #[test]
    fn parses_ranges() {
        use Range::{Full, Part, Unsatisfiable};
        for (value, want) in [
            ("bytes=0-", Part(0, 99)),
            ("bytes=0-0", Part(0, 0)),
            ("bytes=10-19", Part(10, 19)),
            ("bytes=90-1000", Part(90, 99)),
            ("bytes=-10", Part(90, 99)),
            ("bytes=-1000", Part(0, 99)),
            ("Bytes= 5-6", Part(5, 6)),
            ("bytes=100-", Unsatisfiable),
            ("bytes=-0", Unsatisfiable),
            ("bytes=99999999999999999999-", Unsatisfiable),
            ("bytes=20-10", Full),
            ("bytes=0-1,5-6", Full),
            ("bytes=+1-2", Full),
            ("bytes=a-b", Full),
            ("bytes=-", Full),
            ("items=0-1", Full),
            ("", Full),
        ] {
            assert_eq!(parse_range(value, 100), want, "{value}");
        }
        assert_eq!(parse_range("bytes=0-", 0), Unsatisfiable);
    }
}
