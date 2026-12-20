//! Video, audio, HLS, subtitles and artwork.

use std::path::{Path as FsPath, PathBuf};

use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use rusqlite::{Connection, OptionalExtension};
use serde::Deserialize;

use super::extract::{OptionalBody, Params, PathId, blank};
use crate::{
    auth::AuthUser,
    error::{ApiError, ApiResult, OrNotFound},
    ffmpeg::{BASE_ARGS, input_args},
    models::Id,
    parser, paths, queries,
    state::AppState,
    streaming::{self, AudioFormat},
    subtitles as subs,
    transcoder::{PLAYLIST, Plan, Quality, Source, Started},
};

const REVALIDATE: &str = "private, no-cache";

/// Library root and relative path of an item.
fn location(conn: &Connection, table: &str, id: Id) -> ApiResult<(String, String)> {
    conn.prepare_cached(&format!(
        "SELECT l.path, i.path FROM {table} i JOIN libraries l ON l.id = i.library_id WHERE i.id = ?1"
    ))?
    .query_row([id], |r| Ok((r.get(0)?, r.get(1)?)))
    .or_not_found("Item")
}

/// Absolute path of a library file, provided it really is inside its library.
fn resolve(root: &str, rel: &str) -> ApiResult<PathBuf> {
    paths::resolve_in_root(FsPath::new(root), FsPath::new(rel)).map_err(|err| {
        tracing::warn!("cannot serve {rel} from {root}: {err}");
        ApiError::not_found("File")
    })
}

async fn library_file(app: &AppState, table: &'static str, id: Id) -> ApiResult<PathBuf> {
    app.db
        .call(move |conn| {
            let (root, rel) = location(conn, table, id)?;
            resolve(&root, &rel)
        })
        .await
}

pub async fn video(State(app): State<AppState>, PathId(id): PathId<Id>, headers: HeaderMap) -> ApiResult<Response> {
    let path = library_file(&app, "media_items", id).await?;
    streaming::serve_file(&path, streaming::mime_for(&path), REVALIDATE, &headers).await
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum AudioTranscode {
    #[default]
    #[serde(alias = "")]
    None,
    Opus,
    Aac,
}

#[derive(Deserialize)]
pub struct AudioQuery {
    #[serde(default)]
    transcode: AudioTranscode,
    #[serde(default, deserialize_with = "blank")]
    bitrate: Option<u32>,
}

pub async fn audio(
    State(app): State<AppState>,
    PathId(id): PathId<Id>,
    Params(query): Params<AudioQuery>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let path = library_file(&app, "tracks", id).await?;
    let format = match query.transcode {
        AudioTranscode::None => {
            return streaming::serve_file(&path, streaming::mime_for(&path), REVALIDATE, &headers).await;
        }
        AudioTranscode::Opus => AudioFormat::Opus,
        AudioTranscode::Aac => AudioFormat::Aac,
    };
    let bitrate = query.bitrate.unwrap_or(192).clamp(32, 320);
    streaming::transcode_audio(&app.ffmpeg, &app.audio_slots, &path, format, bitrate).await
}

// --- HLS ----------------------------------------------------------------------------

#[derive(Default, Deserialize)]
pub struct HlsRequest {
    quality: Option<Quality>,
    /// Index of the audio stream as listed by `GET /media/:id`.
    audio_track: Option<i64>,
    start_sec: Option<f64>,
}

pub async fn hls_start(
    user: AuthUser,
    State(app): State<AppState>,
    PathId(id): PathId<Id>,
    OptionalBody(request): OptionalBody<HlsRequest>,
) -> ApiResult<Json<Started>> {
    let start_sec = request.start_sec.unwrap_or(0.0);
    if !start_sec.is_finite() || start_sec < 0.0 {
        return Err(ApiError::bad_request("start_sec must not be negative"));
    }
    let source = app.db.call(move |conn| load_source(conn, id, request.audio_track)).await?;
    if !app.ffmpeg.available {
        return Err(ApiError::ffmpeg_missing());
    }
    let plan =
        Plan { source, quality: request.quality.unwrap_or_default(), start_sec, can_tonemap: app.ffmpeg.can_tonemap };
    let detector = app.clone();
    let accel = tokio::task::spawn_blocking(move || detector.hw_accel()).await?;
    let max_jobs = app.settings.read().max_transcode_jobs;
    app.transcoder.start(&app.ffmpeg, &plan, accel, user.id(), max_jobs).await.map(Json)
}

fn load_source(conn: &Connection, id: Id, audio_track: Option<i64>) -> ApiResult<Source> {
    let (root, rel) = location(conn, "media_items", id)?;
    let mut source =
        conn.query_row("SELECT video_codec, pix_fmt, width, height, hdr FROM media_items WHERE id = ?1", [id], |r| {
            Ok(Source {
                path: PathBuf::new(),
                video_codec: r.get(0)?,
                pix_fmt: r.get(1)?,
                width: r.get(2)?,
                height: r.get(3)?,
                hdr: r.get(4)?,
                audio: None,
            })
        })?;
    source.path = resolve(&root, &rel)?;
    let tracks: Vec<(i64, String, Option<i64>)> = conn
        .prepare_cached(
            "SELECT stream_index, codec, channels FROM media_streams
             WHERE media_id = ?1 AND kind = 'audio' ORDER BY stream_index",
        )?
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    source.audio = match audio_track {
        Some(index) => {
            let track = tracks.into_iter().find(|t| t.0 == index);
            Some(track.ok_or_else(|| ApiError::bad_request("audio_track is not an audio stream of this item"))?)
        }
        None => tracks.into_iter().next(),
    };
    Ok(source)
}

async fn hls_file(app: &AppState, user: &AuthUser, id: &str, name: &str, mime: &'static str) -> ApiResult<Response> {
    let path = app.transcoder.file(id, user.id(), name)?;
    let bytes = match tokio::fs::read(path).await {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Err(ApiError::not_found("Segment")),
        Err(err) => return Err(err.into()),
    };
    Ok(([(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, "no-store")], bytes).into_response())
}

pub async fn hls_playlist(user: AuthUser, State(app): State<AppState>, Path(id): Path<String>) -> ApiResult<Response> {
    hls_file(&app, &user, &id, PLAYLIST, "application/vnd.apple.mpegurl").await
}

pub async fn hls_segment(
    user: AuthUser,
    State(app): State<AppState>,
    Path((id, segment)): Path<(String, String)>,
) -> ApiResult<Response> {
    hls_file(&app, &user, &id, &segment, "video/mp2t").await
}

pub async fn hls_stop(user: AuthUser, State(app): State<AppState>, Path(id): Path<String>) -> ApiResult<StatusCode> {
    app.transcoder.stop(&id, user.id())?;
    Ok(StatusCode::NO_CONTENT)
}

// --- Subtitles ----------------------------------------------------------------------

struct SubtitleTrack {
    root: String,
    media: String,
    fingerprint: String,
    codec: String,
    /// Relative path of a sidecar file; `None` for tracks inside the video.
    sidecar: Option<String>,
}

pub async fn subtitles(State(app): State<AppState>, Path((id, track)): Path<(String, String)>) -> ApiResult<Response> {
    let missing = || ApiError::not_found("Subtitle track");
    let id: Id = id.parse().map_err(|_| missing())?;
    let Id(index) = track.strip_suffix(".vtt").and_then(|t| t.parse().ok()).ok_or_else(missing)?;
    let track = app
        .db
        .call(move |conn| {
            conn.prepare_cached(
                "SELECT l.path, m.path, m.fingerprint, s.codec, s.path FROM media_streams s
                 JOIN media_items m ON m.id = s.media_id JOIN libraries l ON l.id = m.library_id
                 WHERE s.media_id = ?1 AND s.stream_index = ?2 AND s.kind = 'subtitle'",
            )?
            .query_row((id, index), |r| {
                Ok(SubtitleTrack {
                    root: r.get(0)?,
                    media: r.get(1)?,
                    fingerprint: r.get(2)?,
                    codec: r.get(3)?,
                    sidecar: r.get(4)?,
                })
            })
            .optional()?
            .ok_or_else(missing)
        })
        .await?;
    let vtt = match &track.sidecar {
        Some(rel) => {
            let bytes = tokio::fs::read(resolve(&track.root, rel)?).await?;
            subs::to_vtt(&bytes, &parser::split_ext(rel).1).ok_or_else(missing)?.into_bytes()
        }
        None => extract_embedded(&app, id, index, &track).await?,
    };
    Ok((
        [
            (header::CONTENT_TYPE, HeaderValue::from_static("text/vtt; charset=utf-8")),
            (header::CACHE_CONTROL, HeaderValue::from_static(REVALIDATE)),
        ],
        vtt,
    )
        .into_response())
}

/// FFmpeg has to read the whole video to collect a subtitle track, so results are cached.
async fn extract_embedded(app: &AppState, id: Id, index: i64, track: &SubtitleTrack) -> ApiResult<Vec<u8>> {
    if !subs::is_text_codec(&track.codec) {
        return Err(ApiError::new(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "subtitle_not_convertible",
            "Image-based subtitles cannot be converted to text",
        ));
    }
    let dir = app.config.data_dir.join("subtitles");
    let cached = dir.join(format!("{id}-{index}-{}.vtt", track.fingerprint.get(..16).unwrap_or("0")));
    if let Ok(vtt) = tokio::fs::read(&cached).await {
        return Ok(vtt);
    }
    if !app.ffmpeg.available {
        return Err(ApiError::ffmpeg_missing());
    }
    let _slot = app.subtitle_slots.acquire().await?;
    // Another request may have produced it while this one was waiting.
    if let Ok(vtt) = tokio::fs::read(&cached).await {
        return Ok(vtt);
    }
    let output = tokio::process::Command::new(&app.ffmpeg.ffmpeg)
        .args(BASE_ARGS)
        .args(input_args(&resolve(&track.root, &track.media)?))
        .args(["-map", &format!("0:{index}"), "-c:s", "webvtt", "-f", "webvtt", "pipe:1"])
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true)
        .output();
    let output = tokio::time::timeout(std::time::Duration::from_secs(600), output).await??;
    if !output.status.success() || !output.stdout.starts_with(b"WEBVTT") {
        tracing::error!("subtitle extraction failed: {}", String::from_utf8_lossy(&output.stderr).trim());
        return Err(ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "subtitle_failed",
            "This subtitle track could not be extracted",
        ));
    }
    tokio::fs::create_dir_all(&dir).await?;
    let tmp = dir.join(format!("{:016x}.tmp", rand::random::<u64>()));
    tokio::fs::write(&tmp, &output.stdout).await?;
    tokio::fs::rename(&tmp, &cached).await?;
    Ok(output.stdout)
}

// --- Artwork ------------------------------------------------------------------------

pub async fn artwork(
    State(app): State<AppState>,
    Path((kind, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let (hash, mime) = app.db.call(move |conn| queries::artwork(conn, &kind, &id)).await?;
    let etag = format!("\"{hash}\"");
    // Artwork URLs contain a version, so a changed image gets a new URL.
    let cache = [(header::ETAG, etag.clone()), (header::CACHE_CONTROL, "private, max-age=2592000".to_owned())];
    if is_cached(&headers, &etag) {
        return Ok((StatusCode::NOT_MODIFIED, cache).into_response());
    }
    let bytes = tokio::fs::read(app.artwork.path(&hash)).await.map_err(|_| ApiError::not_found("Artwork"))?;
    Ok((cache, [(header::CONTENT_TYPE, mime)], bytes).into_response())
}

/// Whether the client's `If-None-Match` already names this entity tag.
fn is_cached(headers: &HeaderMap, etag: &str) -> bool {
    let known = headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok());
    known.is_some_and(|tags| tags.split(',').any(|t| t.trim().trim_start_matches("W/") == etag))
}
