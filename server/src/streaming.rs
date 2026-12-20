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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioFormat {
    Opus,
    Aac,
}

/// Pipes a track through FFmpeg. The process dies as soon as the client disconnects.
pub async fn transcode_audio(
    ffmpeg: &Ffmpeg,
    slots: &Arc<Semaphore>,
    path: &Path,
    format: AudioFormat,
    bitrate_kbps: u32,
) -> ApiResult<Response> {
    if !ffmpeg.available {
        return Err(ApiError::ffmpeg_missing());
    }
    let slot = slots
        .clone()
        .try_acquire_owned()
        .map_err(|_| ApiError::unavailable("transcode_limit", "Too many audio streams are being converted"))?;
    let (codec, container, mime): (&[&str], _, _) = match format {
        AudioFormat::Opus => (&["-c:a", "libopus", "-vbr", "on"], "ogg", "audio/ogg; codecs=opus"),
        AudioFormat::Aac => (&["-c:a", "aac"], "adts", "audio/aac"),
    };
    let mut child = tokio::process::Command::new(&ffmpeg.ffmpeg)
        .args(BASE_ARGS)
        .args(input_args(path))
        .args(["-map", "0:a:0", "-vn", "-sn", "-dn", "-ac", "2", "-ar", "48000"])
        .args(codec)
        .args(["-b:a", &format!("{bitrate_kbps}k"), "-f", container, "pipe:1"])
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
    Ok(([(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, "no-store"), (header::ACCEPT_RANGES, "none")], body)
        .into_response())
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
