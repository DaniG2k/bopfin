//! Files, streams and subtitles, and the decision which of them a client should ask for.

use std::path::Path as FsPath;

use axum::{
    Extension, Json,
    extract::{Path, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use form_urlencoded::Serializer;
use sable_encoding::{hls::SegmentFormat, stream_builder::ContainerHelper};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    auth::{Client, Credentials, is_user, other_user},
    browse::{ItemPath, item_in, path_id},
    dto::{MediaSource, Stream},
    hls,
    id::ItemId,
    items::{self, Loader},
    profile::{self, Conversion, DeviceProfile, Output},
    query::{Body, Params},
    system::duration,
};
use crate::{
    api::stream::{HLS_PLAYLIST, NO_STORE, hls_response, library_file, subtitle_vtt},
    auth::AuthUser,
    error::{ApiError, ApiResult},
    models::Id,
    state::AppState,
    streaming::{self, AudioCodec, AudioContainer, AudioLimits, AudioTarget},
    subtitles,
    transcoder::{Limits, Target},
};

async fn source_of(app: &AppState, user: &AuthUser, id: ItemId) -> ApiResult<MediaSource> {
    let (state, user_id) = (app.clone(), user.id());
    let load = move |conn: &mut rusqlite::Connection| {
        let loader = Loader { conn, jellyfin: &state.jellyfin, user_id, with_sources: true };
        items::load_one(&loader, id)?
            .media_sources
            .and_then(|mut sources| sources.pop())
            .ok_or_else(|| ApiError::not_found("Media source"))
    };
    app.db.call(load).await
}

/// The index of an audio track, unless there is none with that index: clients send -1 or the
/// index from another file when they have no preference.
fn audio_track(source: &MediaSource, wanted: Option<i64>) -> Option<i64> {
    wanted.filter(|index| source.media_streams.iter().any(|s| s.r#type == Stream::AUDIO && s.index == *index))
}

fn width_of(source: &MediaSource) -> Option<u32> {
    let video = source.media_streams.iter().find(|s| s.r#type == Stream::VIDEO)?;
    u32::try_from(video.width?).ok()
}

fn height_of(source: &MediaSource) -> Option<u32> {
    let video = source.media_streams.iter().find(|s| s.r#type == Stream::VIDEO)?;
    u32::try_from(video.height?).ok()
}

/// Whether the segments of something can be listed before they exist.
fn has_length(source: &MediaSource) -> bool {
    source.run_time_ticks.is_some_and(|ticks| ticks > 0)
}

// --- Playback info ------------------------------------------------------------------

/// Comes in the query, in the body, or half and half.
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct InfoRequest {
    userid: Option<String>,
    mediasourceid: Option<String>,
    maxstreamingbitrate: Option<i64>,
    audiostreamindex: Option<i64>,
    subtitlestreamindex: Option<i64>,
    maxaudiochannels: Option<i64>,
    enabledirectplay: Option<bool>,
    enabledirectstream: Option<bool>,
    enabletranscoding: Option<bool>,
    deviceprofile: Option<DeviceProfile>,
}

impl InfoRequest {
    fn with_query(self, params: &Params) -> ApiResult<Self> {
        Ok(Self {
            mediasourceid: self.mediasourceid.or(params.get("mediasourceid").map(str::to_owned)),
            maxstreamingbitrate: self.maxstreamingbitrate.or(params.number("maxstreamingbitrate")?),
            audiostreamindex: self.audiostreamindex.or(params.number("audiostreamindex")?),
            subtitlestreamindex: self.subtitlestreamindex.or(params.number("subtitlestreamindex")?),
            maxaudiochannels: self.maxaudiochannels.or(params.number("maxaudiochannels")?),
            enabledirectstream: self.enabledirectstream.or(params.flag("enabledirectstream")),
            enabledirectplay: self.enabledirectplay.or(params.flag("enabledirectplay")),
            enabletranscoding: self.enabletranscoding.or(params.flag("enabletranscoding")),
            ..self
        })
    }
}

/// What the links of one playback have in common.
struct Links<'a> {
    id: ItemId,
    play_session: &'a str,
    device_id: Option<&'a str>,
    /// Players follow these links without any headers, so they contain the credentials.
    token: &'a str,
}

impl Links<'_> {
    fn to(&self, path: std::fmt::Arguments<'_>, more: &[(&str, Option<String>)]) -> String {
        let mut query = Serializer::new(String::new());
        query.append_pair("MediaSourceId", &self.id.to_string()).append_pair("PlaySessionId", self.play_session);
        query.extend_pairs(self.device_id.map(|id| ("DeviceId", id)));
        query.extend_pairs(more.iter().filter_map(|(name, value)| Some((name, value.as_deref()?))));
        query.append_pair("api_key", self.token);
        format!("{path}?{}", query.finish())
    }
}

pub async fn info(
    user: AuthUser,
    State(app): State<AppState>,
    Extension(credentials): Extension<Credentials>,
    Extension(client): Extension<Client>,
    path: ItemPath,
    params: Params,
    Body(request): Body<InfoRequest>,
) -> ApiResult<Json<Value>> {
    if request.userid.as_deref().is_some_and(|id| !id.is_empty() && !is_user(id, &user.0)) {
        return Err(other_user());
    }
    let id = item_in(&path)?;
    let request = request.with_query(&params)?;
    let wanted = request.mediasourceid.as_deref().filter(|wanted| !wanted.is_empty());
    if wanted.map(path_id).transpose()?.is_some_and(|wanted| wanted != id) {
        return Err(ApiError::not_found("Media source"));
    }
    let mut source = source_of(&app, &user, id).await?;
    let play_session = hex::encode(rand::random::<[u8; 16]>());
    let device_id = client.device_id.as_deref().or(params.get("deviceid"));
    let links = Links { id, play_session: &play_session, device_id, token: &credentials.token };
    let can_encode = |codec: AudioCodec| app.ffmpeg.available && codec.is_available(&app.ffmpeg);
    if !decide(&mut source, &request, &links, can_encode) {
        return Ok(Json(json!({
            "MediaSources": [], "PlaySessionId": play_session, "ErrorCode": "NoCompatibleStream",
        })));
    }
    Ok(Json(json!({ "MediaSources": [source], "PlaySessionId": play_session })))
}

/// Fills in how a file is to be played. `false` if it cannot be.
fn decide(
    source: &mut MediaSource,
    request: &InfoRequest,
    links: &Links<'_>,
    can_encode: impl Fn(AudioCodec) -> bool,
) -> bool {
    let id = links.id;
    let profile = request.deviceprofile.as_ref();
    let audio = audio_track(source, request.audiostreamindex);
    let limit = |wanted: Option<i64>| wanted.filter(|max| *max > 0);
    let max_bitrate = limit(request.maxstreamingbitrate.or(profile.and_then(|p| p.maxstreamingbitrate)));
    let max_channels = limit(request.maxaudiochannels);
    let track = audio.or(source.default_audio_stream_index);
    let channels = source.media_streams.iter().find(|s| s.r#type == Stream::AUDIO && Some(s.index) == track);
    let channels = channels.and_then(|stream| stream.channels);
    let fits = |max: Option<i64>, actual: Option<i64>| max.zip(actual).is_none_or(|(max, actual)| actual <= max);
    let direct = request.enabledirectplay != Some(false)
        && fits(max_bitrate, source.bitrate)
        && fits(max_channels, channels)
        && profile.is_none_or(|p| p.plays(source, track));
    let conversion = if request.enabletranscoding == Some(false) {
        None
    } else {
        // The first one that is possible within all limits.
        profile::conversions(profile, source.video_type.is_some())
            .into_iter()
            .filter(|conversion| can_encode(conversion.output.codec()))
            .find_map(|conversion| {
                let url = transcoding_url(source, &conversion, links, audio, max_bitrate, max_channels)?;
                Some((url, conversion.output))
            })
    };

    source.supports_direct_play = direct;
    // A client that turns down the file but would take it in another container gets it encoded.
    source.supports_direct_stream = direct && request.enabledirectstream != Some(false);
    source.supports_transcoding = conversion.is_some();
    source.default_audio_stream_index = track;
    source.default_subtitle_stream_index = request.subtitlestreamindex.or(source.default_subtitle_stream_index);
    if direct {
        if source.supports_direct_stream {
            let kind = kind_of(source);
            let path = format_args!("/{kind}/{id}/stream.{}", source.container);
            source.direct_stream_url = Some(links.to(path, &[("Static", Some("true".into()))]));
        }
    } else if let Some((url, output)) = conversion {
        // Only now: to some clients, the mere presence of this link is an order.
        source.transcoding_url = Some(url);
        source.transcoding_sub_protocol = output.protocol();
        source.transcoding_container = Some(output.container());
    } else {
        return false;
    }

    for stream in source.media_streams.iter_mut().filter(|s| s.r#type == Stream::SUBTITLE) {
        let reads_it = direct && !stream.is_external && profile.is_none_or(|p| p.reads_embedded(&stream.codec));
        // Profiles are explicit about text, but not all clients mention what they do with images.
        stream.delivery_method = Some(match stream.is_text_subtitle_stream {
            true if reads_it && profile.is_some() => "Embed",
            true => "External",
            false if reads_it => "Embed",
            // Images would have to be drawn into the picture.
            false => "Drop",
        });
        if stream.delivery_method == Some("External") {
            let format = profile.map_or("vtt", DeviceProfile::subtitle_format);
            let path = format_args!("/Videos/{id}/{id}/Subtitles/{}/0/Stream.{format}", stream.index);
            stream.delivery_url = Some(links.to(path, &[]));
            stream.is_external_url = Some(false);
        }
    }
    true
}

fn kind_of(source: &MediaSource) -> &'static str {
    if source.video_type.is_some() { "Videos" } else { "Audio" }
}

/// A link to a conversion that stays within all limits. `None` if that is too much to ask for.
fn transcoding_url(
    source: &MediaSource,
    conversion: &Conversion,
    links: &Links<'_>,
    audio: Option<i64>,
    max_bitrate: Option<i64>,
    max_channels: Option<i64>,
) -> Option<String> {
    let Conversion { output, max_width, max_height, max_video_bitrate, max_audio_bitrate, .. } = *conversion;
    let is_video = source.video_type.is_some();
    let text = |value: Option<i64>| value.map(|value| value.to_string());
    let mut more = vec![
        ("AudioStreamIndex", text(audio.filter(|_| is_video))),
        ("AudioCodec", Some(output.codec().as_str().to_owned())),
        ("MaxStreamingBitrate", text(max_bitrate)),
        ("VideoBitrate", text(max_video_bitrate)),
        ("AudioBitrate", text(max_audio_bitrate)),
        ("MaxAudioChannels", text(max_channels.into_iter().chain(conversion.max_channels).min())),
        ("MaxWidth", text(max_width)),
        ("MaxHeight", text(max_height)),
    ];
    let file = match output {
        Output::Hls(..) => {
            more.push(("SegmentContainer", Some(output.container().to_owned())));
            "master.m3u8".to_owned()
        }
        Output::Http(..) => {
            // Even if the file is in that format already: there is a reason not to play it.
            more.push(("AllowAudioStreamCopy", Some("false".to_owned())));
            format!("stream.{}", output.container())
        }
    };
    let url = links.to(format_args!("/{}/{}/{file}", kind_of(source), links.id), &more);

    // What is going to happen when the client follows it.
    let params = Params::from_uri(&url.parse().ok()?);
    let is_possible = match output {
        Output::Hls(..) if !has_length(source) => false,
        Output::Hls(..) => hls_output(&params, source, |codec| codec == output.codec()).is_ok(),
        Output::Http(_, codec) => AudioTarget::within(&audio_limits(&params).ok()?, codec).is_some(),
    };
    is_possible.then_some(url)
}

// --- Limits -------------------------------------------------------------------------

/// The lowest of several limits. As for Jellyfin, zero and less mean that there is none.
fn lowest(params: &Params, names: &[&str]) -> ApiResult<Option<u64>> {
    let given = names.iter().filter_map(|name| params.number::<i64>(name).transpose());
    let given = given.collect::<ApiResult<Vec<_>>>()?;
    Ok(given.into_iter().filter_map(|limit| u64::try_from(limit).ok()).filter(|limit| *limit > 0).min())
}

fn kbps(params: &Params, names: &[&str]) -> ApiResult<Option<u64>> {
    Ok(lowest(params, names)?.map(|bits| bits / 1000))
}

fn small(limit: Option<u64>) -> Option<u32> {
    limit.map(|limit| u32::try_from(limit).unwrap_or(u32::MAX))
}

fn channels(params: &Params) -> ApiResult<Option<u32>> {
    let names = ["audiochannels", "maxaudiochannels", "transcodingaudiochannels", "transcodingmaxaudiochannels"];
    lowest(params, &names).map(small)
}

fn audio_limits(params: &Params) -> ApiResult<AudioLimits> {
    Ok(AudioLimits {
        total_kbps: kbps(params, &["maxstreamingbitrate"])?,
        audio_kbps: kbps(params, &["audiobitrate"])?,
        channels: channels(params)?,
        sample_rate: small(lowest(params, &["audiosamplerate", "maxaudiosamplerate"])?),
    })
}

fn video_limits(params: &Params) -> ApiResult<Limits> {
    Ok(Limits {
        total_kbps: kbps(params, &["maxstreamingbitrate"])?,
        video_kbps: kbps(params, &["videobitrate"])?,
        audio_kbps: kbps(params, &["audiobitrate"])?,
        max_width: small(lowest(params, &["width", "maxwidth"])?),
        max_height: small(lowest(params, &["height", "maxheight"])?),
        channels: channels(params)?,
    })
}

fn too_low() -> ApiError {
    ApiError::bad_request("Nothing can be converted to a bitrate as low as that")
}

/// What to put into segments, and into which kind of them. The client's list of codecs begins
/// with the one it prefers. AAC takes the place of any that Bopfin cannot produce, as everything
/// that plays HLS plays AAC.
fn hls_output(
    params: &Params,
    source: &MediaSource,
    can_encode: impl Fn(AudioCodec) -> bool,
) -> ApiResult<(SegmentFormat, hls::Output)> {
    let is_video = source.video_type.is_some();
    let container = params.get("segmentcontainer").or(params.get("transcodingcontainer")).unwrap_or("ts");
    let format = profile::segment_format(container);
    let is_possible = |codec: &AudioCodec| {
        let fits = match codec {
            AudioCodec::Mp3 => format == SegmentFormat::MpegTs,
            // Its bitrate cannot be planned with.
            AudioCodec::Flac => !is_video,
            AudioCodec::Aac | AudioCodec::Opus => true,
        };
        fits && can_encode(*codec)
    };
    let codec = params.list("audiocodec", ',').filter_map(AudioCodec::from_name).find(is_possible);
    let codec = codec.unwrap_or(AudioCodec::Aac);
    // There is no standard for them in MPEG-TS.
    let is_fmp4 = matches!(codec, AudioCodec::Opus | AudioCodec::Flac);
    let format = if is_fmp4 { SegmentFormat::Fmp4 } else { format };
    let output = if is_video {
        let audio_track = audio_track(source, params.number("audiostreamindex")?);
        let target =
            Target::within(&video_limits(params)?, codec, width_of(source), height_of(source)).ok_or_else(too_low)?;
        hls::Output::Video { audio_track, target }
    } else {
        hls::Output::Audio(AudioTarget::within(&audio_limits(params)?, codec).ok_or_else(too_low)?)
    };
    Ok((format, output))
}

/// Who asks for a playlist, and with what.
struct Listener {
    user: AuthUser,
    credentials: Credentials,
    client: Client,
}

/// The playlist of a conversion with all of its segments, or one that leads there.
async fn hls_playlist(
    app: &AppState,
    listener: Listener,
    id: ItemId,
    params: &Params,
    master_query: Option<&str>,
) -> ApiResult<Response> {
    let source = source_of(app, &listener.user, id).await?;
    if !app.ffmpeg.available {
        return Err(ApiError::ffmpeg_missing());
    }
    if !has_length(&source) {
        return Err(ApiError::unavailable("transcode_failed", "The length of this file is not known"));
    }
    let (format, output) = hls_output(params, &source, |codec| codec.is_available(&app.ffmpeg))?;
    let playlist = if let Some(query) = master_query {
        hls::master_playlist(output.bandwidth(), query)?
    } else {
        let stream = hls::Stream {
            item: id,
            play_session: params.get("playsessionid").map(str::to_owned),
            device_id: params.get("deviceid").map(str::to_owned).or(listener.client.device_id),
            output,
            format,
            runtime_sec: duration(source.run_time_ticks.unwrap_or(0).unsigned_abs()).as_secs_f64(),
        };
        let query = if listener.credentials.in_query {
            Serializer::new(String::new()).append_pair("api_key", &listener.credentials.token).finish()
        } else {
            String::new()
        };
        let stream_id = app.jellyfin.streams.open(listener.user.id(), stream.clone())?;
        hls::media_playlist(&stream_id, &stream, query)?
    };
    Ok(hls_response(HLS_PLAYLIST, playlist))
}

/// A file from one of the playlists.
pub async fn segment(
    user: AuthUser,
    State(app): State<AppState>,
    Path((id, stream, file)): Path<(String, String, String)>,
) -> ApiResult<Response> {
    let (mime, bytes) = app.jellyfin.streams.file(&app, user.id(), path_id(&id)?, &stream, &file).await?;
    Ok(hls_response(mime, bytes))
}

// --- Files --------------------------------------------------------------------------

/// The table and row of something that has a file.
async fn file_row(app: &AppState, id: ItemId) -> ApiResult<(&'static str, Id)> {
    match id {
        ItemId::Track(id) => Ok(("tracks", Id(id))),
        _ => Ok(("media_items", video_row(app, id).await?)),
    }
}

async fn video_row(app: &AppState, id: ItemId) -> ApiResult<Id> {
    app.db.call(move |conn| items::media_row(conn, id)).await
}

async fn serve_file(path: &FsPath, headers: &HeaderMap) -> ApiResult<Response> {
    streaming::serve_file(path, streaming::mime_for(path), NO_STORE, headers).await
}

pub async fn download(State(app): State<AppState>, path: ItemPath, headers: HeaderMap) -> ApiResult<Response> {
    let (table, id) = file_row(&app, item_in(&path)?).await?;
    let file = library_file(&app, table, id).await?;
    let mut response = serve_file(&file, &headers).await?;
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    // RFC 8187, whose alphabet is a little smaller than that of forms.
    let name: String = form_urlencoded::byte_serialize(name.as_bytes()).collect();
    let name = name.replace('+', "%20").replace('*', "%2A");
    let disposition = HeaderValue::from_str(&format!("attachment; filename*=UTF-8''{name}"))?;
    response.headers_mut().insert(header::CONTENT_DISPOSITION, disposition);
    Ok(response)
}

/// `/Videos/{id}/…`: the file itself under any extension, or one of the playlists.
pub async fn video(
    user: AuthUser,
    State(app): State<AppState>,
    Extension(credentials): Extension<Credentials>,
    Extension(client): Extension<Client>,
    Path((id, file)): Path<(String, String)>,
    params: Params,
    request: axum::extract::Request,
) -> ApiResult<Response> {
    let id = path_id(&id)?;
    if is_stream(&file) {
        let row = video_row(&app, id).await?;
        return serve_file(&library_file(&app, "media_items", row).await?, request.headers()).await;
    }
    let query = request.uri().query().unwrap_or_default();
    let master_query = master_query(&file, query)?;
    hls_playlist(&app, Listener { user, credentials, client }, id, &params, master_query).await
}

/// Which of the two playlists a file is: the query to pass on for the master playlist.
fn master_query<'a>(file: &str, query: &'a str) -> ApiResult<Option<&'a str>> {
    match file {
        "master.m3u8" => Ok(Some(query)),
        "main.m3u8" => Ok(None),
        _ => Err(ApiError::not_found("Endpoint")),
    }
}

/// `stream`, or `stream.` and an extension.
fn is_stream(file: &str) -> bool {
    file.strip_prefix("stream").is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

// --- Audio --------------------------------------------------------------------------

/// `/Audio/{id}/…`: the file if that is fine with the client, or else a conversion.
///
/// `universal` is told what the player can play, in `Container`, and what to convert everything
/// else to. The other links name what the client wants in the first place.
#[allow(clippy::too_many_arguments, reason = "each of them is an extractor")]
pub async fn audio(
    user: AuthUser,
    State(app): State<AppState>,
    Extension(credentials): Extension<Credentials>,
    Extension(client): Extension<Client>,
    Path((id, file)): Path<(String, String)>,
    params: Params,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let item = path_id(&id)?;
    let ItemId::Track(id) = item else { return Err(ApiError::not_found("Track")) };
    let listener = Listener { user, credentials, client };
    let is_universal = file == "universal";
    if !is_universal && !is_stream(&file) {
        let master_query = master_query(&file, uri.query().unwrap_or_default())?;
        return hls_playlist(&app, listener, item, &params, master_query).await;
    }
    let path = library_file(&app, "tracks", Id(id)).await?;
    let extension = crate::parser::split_ext(&path.to_string_lossy()).1;
    let named = file.strip_prefix("stream.").filter(|name| !name.is_empty());
    let is_original_fine = params.flag("static") == Some(true) || {
        let track = app.db.call(move |conn| load_track(conn, id)).await?;
        is_original_wanted(&params, is_universal, named, &extension, &track)?
    };
    if is_original_fine {
        return serve_file(&path, &headers).await;
    }

    if is_universal && params.get("transcodingprotocol").is_some_and(|name| name.eq_ignore_ascii_case("hls")) {
        return hls_playlist(&app, listener, item, &params, None).await;
    }
    let can_encode = |codec: AudioCodec| codec.is_available(&app.ffmpeg);
    let (container, target) = progressive(&params, is_universal, named, can_encode)?;
    if method == Method::HEAD {
        // Not worth starting FFmpeg for.
        return Ok([(header::CONTENT_TYPE, container.mime()), (header::ACCEPT_RANGES, "none")].into_response());
    }
    streaming::transcode_audio(&app.ffmpeg, &app.audio_slots, &path, container, target).await
}

/// What decides whether a player can have the file of a track.
struct Track {
    codec: String,
    bitrate_kbps: Option<u32>,
    channels: Option<u32>,
    sample_rate: Option<u32>,
}

fn load_track(conn: &mut rusqlite::Connection, id: i64) -> ApiResult<Track> {
    let mut query =
        conn.prepare_cached("SELECT codec, bitrate_kbps, channels, sample_rate FROM tracks WHERE id = ?1")?;
    let track = query.query_row([id], |r| {
        Ok(Track { codec: r.get(0)?, bitrate_kbps: r.get(1)?, channels: r.get(2)?, sample_rate: r.get(3)? })
    })?;
    Ok(track)
}

/// Whether a request is best answered with the file as it is.
fn is_original_wanted(
    params: &Params,
    is_universal: bool,
    named: Option<&str>,
    extension: &str,
    track: &Track,
) -> ApiResult<bool> {
    if params.flag("allowaudiostreamcopy") == Some(false) {
        return Ok(false);
    }
    // Settings for conversions say nothing about what the player can play.
    let (bitrates, channels): (&[&str], &[&str]) = if is_universal {
        (&["maxstreamingbitrate"], &["maxaudiochannels"])
    } else {
        (&["maxstreamingbitrate", "audiobitrate"], &["maxaudiochannels", "audiochannels"])
    };
    let fits =
        |max: Option<u64>, actual: Option<u32>| max.zip(actual).is_none_or(|(max, actual)| u64::from(actual) <= max);
    if !fits(kbps(params, bitrates)?, track.bitrate_kbps)
        || !fits(lowest(params, channels)?, track.channels)
        || !fits(lowest(params, &["maxaudiosamplerate"])?, track.sample_rate)
    {
        return Ok(false);
    }
    let mut wanted = params.list("container", ',').chain(named).peekable();
    if wanted.peek().is_none() && is_universal {
        // Nothing can be played, unless the client did not mean to say anything at all.
        let settings = ["transcodingcontainer", "transcodingprotocol", "audiocodec", "audiobitrate"];
        return Ok(settings.iter().all(|name| params.get(name).is_none()));
    }
    let is_container =
        wanted.peek().is_none() || wanted.any(|entry| profile::is_wanted(entry, extension, &track.codec));
    let mut codecs = params.list("audiocodec", ',').peekable();
    let is_codec =
        is_universal || codecs.peek().is_none() || codecs.any(|name| name.eq_ignore_ascii_case(&track.codec));
    Ok(is_container && is_codec)
}

/// What to convert a track to for a client that wants all of it in one response. It gets what
/// it asked for or an error, but nothing that it would take for something else.
fn progressive(
    params: &Params,
    is_universal: bool,
    named: Option<&str>,
    can_encode: impl Fn(AudioCodec) -> bool,
) -> ApiResult<(AudioContainer, AudioTarget)> {
    let limits = audio_limits(params)?;
    let mut names: Vec<&str> = named.into_iter().chain(params.list("transcodingcontainer", ',')).collect();
    if !is_universal {
        names.extend(params.list("container", ',').filter_map(|entry| entry.split('|').next()));
    }
    let is_named = |container: &AudioContainer| {
        names.iter().any(|name| ContainerHelper::contains(Some(name), Some(container.names())))
    };
    let codecs: Vec<&str> = params.list("audiocodec", ',').collect();
    let is_codec = |codec: &AudioCodec| {
        (codecs.is_empty() || codecs.iter().any(|name| name.eq_ignore_ascii_case(codec.as_str()))) && can_encode(*codec)
    };
    let formats = AudioContainer::ALL.into_iter().filter(|container| names.is_empty() || is_named(container));
    let mut formats = formats
        .flat_map(|container| {
            container.codecs().iter().filter(|codec| is_codec(codec)).map(move |codec| (container, *codec))
        })
        .peekable();
    if formats.peek().is_none() {
        return Err(ApiError::new(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "unsupported_format",
            "Music cannot be converted to this format",
        ));
    }
    let mut possible = formats.filter_map(|(container, codec)| Some((container, AudioTarget::within(&limits, codec)?)));
    possible.next().ok_or_else(too_low)
}

// --- Subtitles ----------------------------------------------------------------------

/// Text of a subtitle track from the beginning of the video, which is where the timelines of
/// all streams begin, too. So a start position in the path changes nothing.
pub async fn subtitle(State(app): State<AppState>, path: ItemPath) -> ApiResult<Response> {
    let missing = || ApiError::not_found("Subtitle track");
    let part = |name: &str| path.get(name).map_or("", String::as_str);
    let id = item_in(&path)?;
    if path_id(part("source"))? != id {
        return Err(missing());
    }
    let index = part("index").parse().map_err(|_| missing())?;
    let as_srt = match part("file") {
        "stream.vtt" => false,
        "stream.srt" | "stream.subrip" => true,
        _ => return Err(missing()),
    };
    let row = video_row(&app, id).await?;
    let vtt = subtitle_vtt(&app, row, index).await?;
    let (mime, text) = if as_srt {
        ("application/x-subrip; charset=utf-8", subtitles::vtt_to_srt(&String::from_utf8_lossy(&vtt)).into_bytes())
    } else {
        ("text/vtt; charset=utf-8", vtt)
    };
    Ok(([(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, NO_STORE)], text).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINKS: Links<'_> =
        Links { id: ItemId::Movie(7), play_session: "abc", device_id: Some("tv & co"), token: "secret" };

    fn source() -> MediaSource {
        let stream = |kind, index, codec: &str, is_text| Stream {
            r#type: kind,
            index,
            codec: codec.into(),
            is_text_subtitle_stream: is_text,
            ..Stream::default()
        };
        MediaSource {
            container: "mkv".into(),
            video_type: Some("VideoFile"),
            bitrate: Some(8_000_000),
            run_time_ticks: Some(6_000_000_000),
            media_streams: vec![
                stream(Stream::VIDEO, 0, "hevc", false),
                stream(Stream::AUDIO, 1, "ac3", false),
                stream(Stream::SUBTITLE, 2, "subrip", true),
                stream(Stream::SUBTITLE, 3, "hdmv_pgs_subtitle", false),
            ],
            default_audio_stream_index: Some(1),
            ..MediaSource::default()
        }
    }

    fn request(value: Value) -> InfoRequest {
        serde_json::from_value(value).unwrap()
    }

    fn deliveries(source: &MediaSource) -> Vec<&'static str> {
        source.media_streams.iter().filter_map(|s| s.delivery_method).collect()
    }

    #[test]
    fn a_file_the_client_can_play_is_not_transcoded() {
        let mut played = source();
        assert!(decide(&mut played, &InfoRequest::default(), &LINKS, |_| true));
        assert!(played.supports_direct_play && played.supports_transcoding && played.transcoding_url.is_none());
        let url = played.direct_stream_url.as_deref().unwrap();
        assert!(url.starts_with(&format!("/Videos/{}/stream.mkv?", LINKS.id)), "{url}");
        assert!(url.contains("DeviceId=tv+%26+co") && url.ends_with("&Static=true&api_key=secret"), "{url}");
        assert_eq!(deliveries(&played), ["External", "Embed"]);

        let vlc = json!({ "deviceprofile": {
            "directplayprofiles": [{ "type": "Video" }],
            "subtitleprofiles": [{ "format": "subrip", "method": "Embed" }],
        }});
        let mut played = source();
        assert!(decide(&mut played, &request(vlc), &LINKS, |_| false));
        assert!(played.supports_direct_play && !played.supports_transcoding);
        assert_eq!(deliveries(&played), ["Embed", "Drop"]);
    }

    #[test]
    fn anything_else_is_transcoded_if_possible() {
        let apple = json!({ "directplayprofiles": [{ "type": "Video", "container": "mp4" }] });
        for reason in [
            json!({ "deviceprofile": apple }),
            json!({ "maxstreamingbitrate": 4_000_000 }),
            json!({ "enabledirectplay": false }),
        ] {
            let mut played = source();
            assert!(decide(&mut played, &request(reason.clone()), &LINKS, |_| true), "{reason}");
            assert!(!played.supports_direct_play && played.direct_stream_url.is_none(), "{reason}");
            let url = played.transcoding_url.as_deref().unwrap();
            assert!(url.starts_with(&format!("/Videos/{}/master.m3u8?", LINKS.id)), "{url}");
            assert_eq!((played.transcoding_sub_protocol, played.transcoding_container), ("hls", Some("ts")));
            // Neither of them is in the stream.
            assert_eq!(deliveries(&played), ["External", "Drop"]);
            assert!(!decide(&mut source(), &request(reason), &LINKS, |_| false));
        }
        let nothing = json!({ "enabledirectplay": false, "enabletranscoding": false });
        assert!(!decide(&mut source(), &request(nothing), &LINKS, |_| true));
    }

    fn params(query: &str) -> Params {
        Params::from_uri(&format!("/?{query}").parse().unwrap())
    }

    fn music() -> MediaSource {
        let audio = Stream { r#type: Stream::AUDIO, codec: "flac".into(), channels: Some(2), ..Stream::default() };
        MediaSource {
            container: "flac".into(),
            bitrate: Some(900_000),
            run_time_ticks: Some(1_800_000_000),
            media_streams: vec![audio],
            default_audio_stream_index: Some(0),
            ..MediaSource::default()
        }
    }

    /// The link that a client gets which cannot play the file, but has these transcoding profiles.
    fn converted(mut source: MediaSource, profiles: Value, more: Value) -> Option<(MediaSource, String)> {
        let mut body = json!({ "deviceprofile": { "transcodingprofiles": profiles } });
        body.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let is_possible = decide(&mut source, &request(body), &LINKS, |_| true);
        assert_eq!(is_possible, source.supports_transcoding);
        source.transcoding_url.clone().map(|url| (source, url))
    }

    #[test]
    fn conversions_follow_the_profile() {
        let video = |protocol: &str, container: &str, audio: &str| {
            json!([{ "type": "Video", "protocol": protocol, "container": container, "videocodec": "h264",
                     "audiocodec": audio, "context": "Streaming", "maxaudiochannels": "6" }])
        };
        let (played, url) = converted(source(), video("hls", "mp4", "aac,ac3"), json!({})).unwrap();
        assert_eq!((played.transcoding_sub_protocol, played.transcoding_container), ("hls", Some("mp4")));
        assert!(url.contains("AudioCodec=aac&MaxAudioChannels=6&SegmentContainer=mp4&"), "{url}");
        let (_, url) = converted(source(), video("hls", "ts", "mp3"), json!({ "maxaudiochannels": 2 })).unwrap();
        assert!(url.contains("AudioCodec=mp3&MaxAudioChannels=2&SegmentContainer=ts&"), "{url}");
        for nothing in [video("http", "mkv", "aac"), video("hls", "ts", "ac3"), json!([])] {
            assert!(converted(source(), nothing.clone(), json!({})).is_none(), "{nothing}");
        }
        // Without a length, there is no telling which segments there will be.
        let endless = MediaSource { run_time_ticks: None, ..source() };
        assert!(converted(endless, video("hls", "ts", "aac"), json!({})).is_none());

        let audio = |protocol: &str, container: &str, codec: &str| json!({ "type": "Audio", "protocol": protocol, "container": container, "audiocodec": codec });
        let (played, url) = converted(music(), json!([audio("hls", "ts", "aac")]), json!({})).unwrap();
        assert_eq!((played.transcoding_sub_protocol, played.transcoding_container), ("hls", Some("ts")));
        assert!(url.starts_with(&format!("/Audio/{}/master.m3u8?", LINKS.id)), "{url}");
        let lossless_first = json!([audio("http", "flac", "flac"), audio("http", "mp3", "mp3")]);
        let (_, url) = converted(music(), lossless_first.clone(), json!({})).unwrap();
        assert!(url.starts_with(&format!("/Audio/{}/stream.flac?", LINKS.id)), "{url}");
        assert!(url.contains("AllowAudioStreamCopy=false"), "{url}");
        // Too large for this connection, so the client's second choice it is.
        let (_, url) = converted(music(), lossless_first, json!({ "maxstreamingbitrate": 500_000 })).unwrap();
        assert!(url.starts_with(&format!("/Audio/{}/stream.mp3?", LINKS.id)), "{url}");
    }

    #[test]
    fn nothing_fits_into_no_bandwidth() {
        for (max, is_possible) in [(1, false), (200_000, false), (256_000, true), (420_000, true)] {
            let request = request(json!({ "maxstreamingbitrate": max }));
            assert_eq!(decide(&mut source(), &request, &LINKS, |_| true), is_possible, "{max}");
        }
        assert!(!decide(&mut music(), &request(json!({ "maxstreamingbitrate": 1 })), &LINKS, |_| true));
    }

    #[test]
    fn the_file_is_played_in_the_ways_the_client_allows() {
        let of = |more: Value| {
            let mut played = source();
            played.media_streams[1].channels = Some(6);
            let is_possible = decide(&mut played, &request(more), &LINKS, |_| true);
            assert!(is_possible);
            // Jellyfin for Android TV insists on a link for whatever is said to be supported.
            assert!(played.supports_direct_play || !played.supports_direct_stream);
            assert_eq!(played.supports_direct_stream, played.direct_stream_url.is_some());
            (played.supports_direct_play, played.supports_direct_stream, played.transcoding_url.is_some())
        };
        assert_eq!(of(json!({})), (true, true, false));
        assert_eq!(of(json!({ "enabledirectstream": false })), (true, false, false));
        assert_eq!(of(json!({ "enabledirectplay": false })), (false, false, true));
        assert_eq!(of(json!({ "maxaudiochannels": 6 })), (true, true, false));
        assert_eq!(of(json!({ "maxaudiochannels": 2 })), (false, false, true));
    }

    #[test]
    fn streams_stay_within_limits() {
        let bandwidth = |query: &str| {
            let output = hls_output(&params(query), &source(), |_| true);
            output.map(|(_, output)| output.bandwidth())
        };
        for total in [256_000, 320_000, 420_000, 720_000, 1_500_000, 4_000_000, 9_000_000] {
            let actual = bandwidth(&format!("maxstreamingbitrate={total}")).unwrap();
            assert!(actual <= total && actual * 10 > total * 9, "{actual} of {total}");
        }
        assert_eq!(bandwidth("maxstreamingbitrate=0").unwrap(), bandwidth("").unwrap());
        assert!(bandwidth("videobitrate=1000000").unwrap() < bandwidth("").unwrap());
        for query in ["maxstreamingbitrate=1", "videobitrate=1", "audiobitrate=1"] {
            assert_eq!(bandwidth(query).unwrap_err().status, 400, "{query}");
        }
    }

    #[test]
    fn segments_contain_what_the_client_prefers() {
        let of = |query: &str, source: &MediaSource| {
            let (format, output) = hls_output(&params(query), source, |_| true).unwrap();
            let codec = match output {
                hls::Output::Video { target, .. } => target.audio.codec,
                hls::Output::Audio(target) => target.codec,
            };
            (format, codec)
        };
        use AudioCodec::{Aac, Flac, Mp3, Opus};
        use SegmentFormat::{Fmp4, MpegTs};
        for (query, video, audio) in [
            ("", (MpegTs, Aac), (MpegTs, Aac)),
            ("segmentcontainer=mp4&audiocodec=aac", (Fmp4, Aac), (Fmp4, Aac)),
            ("segmentcontainer=ts&audiocodec=ac3,mp3,aac", (MpegTs, Mp3), (MpegTs, Mp3)),
            ("segmentcontainer=mp4&audiocodec=mp3", (Fmp4, Aac), (Fmp4, Aac)),
            ("segmentcontainer=mp4&audiocodec=opus", (Fmp4, Opus), (Fmp4, Opus)),
            ("segmentcontainer=ts&audiocodec=flac", (MpegTs, Aac), (Fmp4, Flac)),
            ("segmentcontainer=ts&audiocodec=vorbis", (MpegTs, Aac), (MpegTs, Aac)),
        ] {
            assert_eq!((of(query, &source()), of(query, &music())), (video, audio), "{query}");
        }
    }

    #[test]
    fn originals_are_for_those_who_can_play_them() {
        let track =
            Track { codec: "alac".into(), bitrate_kbps: Some(900), channels: Some(2), sample_rate: Some(96_000) };
        let of = |query: &str, file: Option<&str>, is_universal| {
            is_original_wanted(&params(query), is_universal, file, "m4a", &track).unwrap()
        };
        for (query, want) in [
            ("", true),
            ("container=mp3,m4a", true),
            ("container=mp4%7Caac", false),
            ("container=mp4%7Caac%7Calac", true),
            ("container=mp3&transcodingcontainer=ts", false),
            // Settings for the conversion that is not needed.
            ("container=m4a&transcodingcontainer=ts&audiocodec=aac&audiobitrate=64000", true),
            // Finamp's downloads.
            ("transcodingcontainer=aac&audiocodec=aac&audiobitrate=128000", false),
            ("audiobitrate=2000000", false),
            ("container=m4a&maxstreamingbitrate=320000", false),
            ("container=m4a&maxstreamingbitrate=140000000", true),
            ("container=m4a&maxaudiochannels=1", false),
            ("container=m4a&maxaudiosamplerate=48000", false),
        ] {
            assert_eq!(of(query, None, true), want, "{query}");
        }
        for (query, file, want) in [
            ("", None, true),
            ("", Some("m4a"), true),
            ("", Some("mp3"), false),
            ("audiocodec=aac", Some("m4a"), false),
            ("audiocodec=aac,alac", Some("m4a"), true),
            ("audiobitrate=128000", None, false),
            ("allowaudiostreamcopy=false", None, false),
        ] {
            assert_eq!(of(query, file, false), want, "{query} {file:?}");
        }
    }

    #[test]
    fn music_is_converted_to_what_was_asked_for() {
        let of = |query: &str, file: Option<&str>| {
            progressive(&params(query), file.is_none(), file, |_| true)
                .map(|(container, target)| (container, target.codec, target.kbps))
                .map_err(|err| err.status.as_u16())
        };
        use AudioCodec::{Aac, Flac, Mp3, Opus};
        for (query, want) in [
            ("container=flac", Ok((AudioContainer::Adts, Aac, 192))),
            ("transcodingcontainer=aac&audiocodec=aac&audiobitrate=128000", Ok((AudioContainer::Adts, Aac, 128))),
            ("transcodingcontainer=mp3&audiocodec=mp3", Ok((AudioContainer::Mp3, Mp3, 192))),
            ("transcodingcontainer=ogg&audiocodec=opus", Ok((AudioContainer::Ogg, Opus, 192))),
            ("transcodingcontainer=mp4&audiocodec=opus", Ok((AudioContainer::Mp4, Opus, 192))),
            ("transcodingcontainer=ts", Ok((AudioContainer::MpegTs, Aac, 192))),
            ("audiocodec=flac", Ok((AudioContainer::Flac, Flac, 192))),
            ("audiocodec=opus", Ok((AudioContainer::Ogg, Opus, 192))),
            ("transcodingcontainer=mp3&audiocodec=aac", Err(415)),
            ("transcodingcontainer=ogg&audiocodec=vorbis", Err(415)),
            ("transcodingcontainer=wma", Err(415)),
            ("transcodingcontainer=mp3&audiobitrate=1", Err(400)),
            ("audiocodec=flac&maxstreamingbitrate=320000", Err(400)),
        ] {
            assert_eq!(of(query, None), want, "{query}");
        }
        assert_eq!(of("", Some("mp3")), Ok((AudioContainer::Mp3, Mp3, 192)));
        assert_eq!(of("audiocodec=aac", Some("mp4")), Ok((AudioContainer::Mp4, Aac, 192)));
        let without_mp3 = progressive(&params(""), false, Some("mp3"), |codec| codec != Mp3);
        assert_eq!(without_mp3.unwrap_err().status, 415);
    }
}
