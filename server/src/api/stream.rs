//! Video, audio, HLS, subtitles and artwork.

use std::{
    path::{Path as FsPath, PathBuf},
    time::{Duration, Instant},
};

use axum::{
    Extension, Json,
    body::Body,
    extract::{Path, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    response::{IntoResponse, Response},
};
use futures_util::StreamExt;
use rusqlite::{Connection, OptionalExtension};
use sable_encoding::hls::SegmentFormat;
use serde::{Deserialize, Serialize};

use super::extract::{self, OptionalBody, Params, PathId, blank};
use crate::{
    airplay::{self, Link, Stream},
    auth::{self, AuthUser, SignIn},
    error::{ApiError, ApiResult, OrNotFound},
    ffmpeg::{BASE_ARGS, input_args},
    models::Id,
    parser, paths, queries,
    state::AppState,
    streaming::{self, AudioCodec, AudioContainer, AudioTarget},
    subtitles as subs,
    transcoder::{AudioPlan, PLAYLIST, Plan, Quality, Source, Started, Target},
};

const REVALIDATE: &str = "private, no-cache";
pub(crate) const NO_STORE: &str = "no-store";
pub(crate) const HLS_PLAYLIST: &str = "application/vnd.apple.mpegurl";
const HLS_COMPLETE_HEADER: &str = "x-bopfin-hls-complete";
const HLS_SEGMENT: &str = "video/mp2t";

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

/// Absolute path of the file behind a row of `media_items` or `tracks`.
pub(crate) async fn library_file(app: &AppState, table: &'static str, id: Id) -> ApiResult<PathBuf> {
    app.db
        .call(move |conn| {
            let (root, rel) = location(conn, table, id)?;
            resolve(&root, &rel)
        })
        .await
}

async fn serve_video(app: &AppState, id: Id, cache: &'static str, headers: &HeaderMap) -> ApiResult<Response> {
    let path = library_file(app, "media_items", id).await?;
    streaming::serve_file(&path, streaming::mime_for(&path), cache, headers).await
}

pub async fn video(State(app): State<AppState>, PathId(id): PathId<Id>, headers: HeaderMap) -> ApiResult<Response> {
    serve_video(&app, id, REVALIDATE, &headers).await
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
    let (container, codec) = match query.transcode {
        AudioTranscode::None => {
            return streaming::serve_file(&path, streaming::mime_for(&path), REVALIDATE, &headers).await;
        }
        AudioTranscode::Opus => (AudioContainer::Ogg, AudioCodec::Opus),
        AudioTranscode::Aac => (AudioContainer::Adts, AudioCodec::Aac),
    };
    let kbps = query.bitrate.unwrap_or(AudioTarget::DEFAULT_KBPS).clamp(AudioTarget::MIN_KBPS, AudioTarget::MAX_KBPS);
    let target = AudioTarget::stereo(codec, kbps);
    streaming::transcode_audio(&app.ffmpeg, &app.audio_slots, &path, container, target).await
}

// --- HLS ----------------------------------------------------------------------------

#[derive(Default, Deserialize)]
pub struct HlsRequest {
    pub quality: Option<Quality>,
    /// Index of the audio stream as listed by `GET /media/:id`.
    pub audio_track: Option<i64>,
    pub start_sec: Option<f64>,
    /// See [`Plan::whole_timeline`].
    #[serde(skip)]
    pub whole_timeline: bool,
    /// See [`Plan::target`].
    #[serde(skip)]
    pub target: Option<Target>,
    #[serde(skip)]
    pub segments: SegmentFormat,
}

pub async fn hls_start(
    user: AuthUser,
    State(app): State<AppState>,
    PathId(id): PathId<Id>,
    OptionalBody(request): OptionalBody<HlsRequest>,
) -> ApiResult<Json<Started>> {
    start_hls(&app, user.id(), id, request).await.map(Json)
}

/// Starts a transcoder session that belongs to `user_id`.
pub(crate) async fn start_hls(app: &AppState, user_id: i64, id: Id, request: HlsRequest) -> ApiResult<Started> {
    let start_sec = request.start_sec.unwrap_or(0.0);
    if !start_sec.is_finite() || start_sec < 0.0 {
        return Err(ApiError::bad_request("start_sec must not be negative"));
    }
    let source = app.db.call(move |conn| load_source(conn, id, request.audio_track)).await?;
    if !app.ffmpeg.available {
        return Err(ApiError::ffmpeg_missing());
    }
    let plan = Plan {
        source,
        quality: request.quality.unwrap_or_default(),
        start_sec,
        can_tonemap: app.ffmpeg.can_tonemap,
        whole_timeline: request.whole_timeline,
        target: request.target,
        segments: request.segments,
    };
    let detector = app.clone();
    let accel = tokio::task::spawn_blocking(move || detector.hw_accel()).await?;
    let max_jobs = app.settings.read().max_transcode_jobs;
    app.transcoder.start(&app.ffmpeg, &plan, accel, user_id, max_jobs).await
}

/// Starts a transcoder session for a track, whose segments are part of a playlist of all of it.
pub(crate) async fn start_audio_hls(
    app: &AppState,
    user_id: i64,
    track: Id,
    target: AudioTarget,
    segments: SegmentFormat,
    start_sec: f64,
) -> ApiResult<Started> {
    let path = library_file(app, "tracks", track).await?;
    if !app.ffmpeg.available {
        return Err(ApiError::ffmpeg_missing());
    }
    app.transcoder.start_audio(&app.ffmpeg, &AudioPlan { path, target, segments, start_sec }, user_id).await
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

async fn hls_read(app: &AppState, user: &AuthUser, id: &str, name: &str) -> ApiResult<Vec<u8>> {
    let path = app.transcoder.file(id, user.id(), name)?;
    match tokio::fs::read(path).await {
        Ok(bytes) => Ok(bytes),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Err(ApiError::not_found("Segment")),
        Err(err) => Err(err.into()),
    }
}

pub(crate) fn hls_response(mime: &'static str, body: impl Into<Body>) -> Response {
    ([(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, NO_STORE)], body.into()).into_response()
}

fn hls_playlist_response(body: impl Into<Body>, complete: bool) -> Response {
    (
        [
            (header::CONTENT_TYPE, HLS_PLAYLIST),
            (header::CACHE_CONTROL, NO_STORE),
            (header::HeaderName::from_static(HLS_COMPLETE_HEADER), if complete { "true" } else { "false" }),
        ],
        body.into(),
    )
        .into_response()
}

pub async fn hls_playlist(
    user: AuthUser,
    State(app): State<AppState>,
    Path(id): Path<String>,
    method: Method,
) -> ApiResult<Response> {
    let body = if method == Method::HEAD {
        app.transcoder.file(&id, user.id(), PLAYLIST)?;
        Body::empty()
    } else {
        Body::from(hls_read(&app, &user, &id, PLAYLIST).await?)
    };
    Ok(hls_playlist_response(body, app.transcoder.is_complete(&id, user.id())))
}

pub async fn hls_segment(
    user: AuthUser,
    State(app): State<AppState>,
    Path((id, segment)): Path<(String, String)>,
) -> ApiResult<Response> {
    Ok(hls_response(HLS_SEGMENT, hls_read(&app, &user, &id, &segment).await?))
}

pub async fn hls_stop(user: AuthUser, State(app): State<AppState>, Path(id): Path<String>) -> ApiResult<StatusCode> {
    app.transcoder.stop(&id, user.id())?;
    Ok(StatusCode::NO_CONTENT)
}

// --- AirPlay ------------------------------------------------------------------------

/// Name of the original file behind a link.
const VIDEO: &str = "video";
/// How long the first playlist is held back until it is worth starting with.
const AIRPLAY_START_WAIT: Duration = Duration::from_secs(3);

/// What to make a link for: an item to play directly, or a running HLS session.
#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum AirplayRequest {
    Video { media_id: Id },
    Hls { session_id: String },
}

#[derive(Serialize)]
pub struct AirplayLink {
    token: String,
    url: String,
}

pub async fn airplay_create(
    user: AuthUser,
    Extension(sign_in): Extension<SignIn>,
    State(app): State<AppState>,
    extract::Body(request): extract::Body<AirplayRequest>,
) -> ApiResult<impl IntoResponse> {
    let (stream, file) = match request {
        AirplayRequest::Video { media_id } => {
            library_file(&app, "media_items", media_id).await?;
            (Stream::Video(media_id), VIDEO)
        }
        AirplayRequest::Hls { session_id } => {
            app.transcoder.file(&session_id, user.id(), PLAYLIST)?;
            (Stream::Hls(session_id), PLAYLIST)
        }
    };
    let token = app.airplay.create(stream, user.id(), sign_in);
    Ok(([(header::CACHE_CONTROL, NO_STORE)], Json(AirplayLink { url: airplay::url(&token, file), token })))
}

pub async fn airplay_remove(
    user: AuthUser,
    State(app): State<AppState>,
    Path(token): Path<String>,
) -> ApiResult<StatusCode> {
    if app.airplay.remove(&token, user.id()) { Ok(StatusCode::NO_CONTENT) } else { Err(ApiError::not_found("Link")) }
}

/// The only stream route without [`auth::require_auth`]. It checks the session behind the link
/// on every request instead, so that signing out ends playback on the receiver as well.
pub async fn airplay_file(
    State(app): State<AppState>,
    Path((token, file)): Path<(String, String)>,
    method: Method,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let missing = || ApiError::not_found("Stream");
    let link = app.airplay.get(&token).ok_or_else(missing)?;
    let sign_in = link.sign_in.clone();
    let Some(user) = app.db.call(move |conn| Ok(auth::find_session(conn, &sign_in)?)).await? else {
        app.airplay.revoke(&token);
        return Err(missing());
    };
    let user = AuthUser(user);
    let response = match &link.stream {
        Stream::Video(id) if file == VIDEO => {
            let response = serve_video(&app, *id, NO_STORE, &headers).await?;
            if response.status().is_success() { keep_alive(response, link.clone()) } else { response }
        }
        Stream::Video(_) => return Err(missing()),
        Stream::Hls(session) if file == PLAYLIST => {
            let body = if method == Method::HEAD {
                app.transcoder.file(session, user.id(), PLAYLIST)?;
                Body::empty()
            } else {
                Body::from(airplay_playlist(&app, &user, session).await?)
            };
            hls_playlist_response(body, app.transcoder.is_complete(session, user.id()))
        }
        Stream::Hls(session) => hls_response(HLS_SEGMENT, hls_read(&app, &user, session, &file).await?),
    };
    link.touch();
    Ok(response)
}

/// A receiver may fetch a whole film with one request, during which its link is in use.
fn keep_alive(response: Response, link: Link) -> Response {
    response.map(|body| Body::from_stream(body.into_data_stream().inspect(move |_| link.touch())))
}

async fn airplay_playlist(app: &AppState, user: &AuthUser, session: &str) -> ApiResult<String> {
    let deadline = Instant::now() + AIRPLAY_START_WAIT;
    loop {
        let playlist = String::from_utf8(hls_read(app, user, session, PLAYLIST).await?)?;
        if airplay::is_enough_to_start(&playlist) || Instant::now() > deadline {
            return Ok(airplay::from_the_beginning(&playlist));
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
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
    let vtt = subtitle_vtt(&app, id, index).await?;
    Ok((
        [
            (header::CONTENT_TYPE, HeaderValue::from_static("text/vtt; charset=utf-8")),
            (header::CACHE_CONTROL, HeaderValue::from_static(REVALIDATE)),
        ],
        vtt,
    )
        .into_response())
}

/// A subtitle track of a video as WebVTT, wherever it comes from.
pub(crate) async fn subtitle_vtt(app: &AppState, id: Id, index: i64) -> ApiResult<Vec<u8>> {
    let missing = || ApiError::not_found("Subtitle track");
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
    match &track.sidecar {
        Some(rel) => {
            let bytes = tokio::fs::read(resolve(&track.root, rel)?).await?;
            Ok(subs::to_vtt(&bytes, &parser::split_ext(rel).1).ok_or_else(missing)?.into_bytes())
        }
        None => extract_embedded(app, id, index, &track).await,
    }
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
    serve_artwork(&app, &hash, mime, VERSIONED_ARTWORK, &headers).await
}

/// Artwork URLs contain a version, so a changed image gets a new URL.
pub(crate) const VERSIONED_ARTWORK: &str = "private, max-age=2592000";

/// Sends an image from the artwork store, unless the client has it.
pub(crate) async fn serve_artwork(
    app: &AppState,
    hash: &str,
    mime: String,
    cache: &'static str,
    headers: &HeaderMap,
) -> ApiResult<Response> {
    let etag = format!("\"{hash}\"");
    let cache = [(header::ETAG, etag.clone()), (header::CACHE_CONTROL, cache.to_owned())];
    if is_cached(headers, &etag) {
        return Ok((StatusCode::NOT_MODIFIED, cache).into_response());
    }
    let bytes = tokio::fs::read(app.artwork.path(hash)).await.map_err(|_| ApiError::not_found("Artwork"))?;
    Ok((cache, [(header::CONTENT_TYPE, mime)], bytes).into_response())
}

/// Whether the client's `If-None-Match` already names this entity tag.
fn is_cached(headers: &HeaderMap, etag: &str) -> bool {
    let known = headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok());
    known.is_some_and(|tags| tags.split(',').any(|t| t.trim().trim_start_matches("W/") == etag))
}
