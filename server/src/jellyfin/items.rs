//! Turns Bopfin's rows into Jellyfin's items.

use std::collections::HashMap;

use rusqlite::{Connection, Row, params};
use sable_encoding::media_stream::{MediaStream, StreamKind};

use super::{
    Jellyfin,
    catalog::Kind,
    dto::{BaseItem, MediaSource, NameId, Stream, UserData, date, date_of_year},
    id::ItemId,
    images::{self, Art},
    system::ticks,
};
use crate::{
    error::{ApiError, ApiResult},
    models::{Album, Artist, Id, MediaItem, Playlist, ShowId, ShowSummary, Track},
    parser, queries, subtitles,
};

/// Whom items are loaded for, and how much of them.
pub struct Loader<'a> {
    pub conn: &'a Connection,
    pub jellyfin: &'a Jellyfin,
    pub user_id: i64,
    /// Whether to include files and streams. Lists leave them out unless asked.
    pub with_sources: bool,
}

/// How much of a show, a season or an album the user has played.
#[derive(Clone, Copy, Default)]
struct Played {
    total: i64,
    played: i64,
}

/// What [`MediaItem`] does not contain.
struct MediaExtra {
    path: String,
    pix_fmt: Option<String>,
    tmdb_id: Option<i64>,
    last_played: Option<String>,
}

struct TrackExtra {
    path: String,
    album_artist_id: i64,
}

fn tmdb(id: Option<i64>) -> std::collections::BTreeMap<&'static str, String> {
    // Negative when only the id is known, zero when there is none.
    id.filter(|id| *id != 0).map(|id| ("Tmdb", id.unsigned_abs().to_string())).into_iter().collect()
}

/// Where a file is, starting from the name of its library. Clients take file names apart, but
/// where a library is on the server is not for them to know.
const LIBRARY_PATH: &str = "'/' || l.name || '/' || i.path";

fn season_name(number: i64) -> String {
    if number == 0 { "Specials".to_owned() } else { format!("Season {number}") }
}

fn season_of(show: ShowId, number: Option<i64>) -> ItemId {
    let season_number = number.and_then(|n| i32::try_from(n).ok()).unwrap_or(0);
    ItemId::Season { show_id: show.0, season_number }
}

/// A map from the first column of a query with one parameter: a list of ids.
fn rows_by_id<V>(
    conn: &Connection,
    sql: &str,
    user_id: i64,
    ids: &[i64],
    map: fn(&Row<'_>) -> rusqlite::Result<(i64, V)>,
) -> ApiResult<HashMap<i64, V>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let mut stmt = conn.prepare_cached(sql)?;
    Ok(stmt.query_map(params![user_id, serde_json::to_string(ids)?], map)?.collect::<Result<_, _>>()?)
}

/// Loads items in the order of their ids. Those that do not exist, or belong to somebody
/// else, are skipped. Takes a fixed number of queries, however many items there are.
pub fn load(loader: &Loader<'_>, ids: &[ItemId]) -> ApiResult<Vec<BaseItem>> {
    let mut found: HashMap<ItemId, BaseItem> = HashMap::with_capacity(ids.len());
    let rows = |pick: fn(ItemId) -> Option<i64>| -> Vec<i64> { ids.iter().copied().filter_map(pick).collect() };
    let (conn, user_id) = (loader.conn, loader.user_id);

    let media = rows(|id| if let ItemId::Movie(id) | ItemId::Episode(id) = id { Some(id) } else { None });
    let shows = rows(|id| if let ItemId::Show(id) | ItemId::Season { show_id: id, .. } = id { Some(id) } else { None });
    let tracks = rows(|id| if let ItemId::Track(id) = id { Some(id) } else { None });
    let albums = rows(|id| if let ItemId::Album(id) = id { Some(id) } else { None });
    let artists = rows(|id| if let ItemId::Artist(id) = id { Some(id) } else { None });

    // Images of the items themselves and of what they belong to.
    let media_items = queries::media_by_ids(conn, user_id, &media)?;
    let track_items = queries::tracks_by_ids(conn, user_id, &tracks)?;
    let parents = media_items.iter().filter_map(|m| m.show_id).map(|show| ItemId::Show(show.0));
    let parents = parents.chain(track_items.iter().map(|t| ItemId::Album(t.album_id.0)));
    let art = images::art(conn, &ids.iter().copied().chain(parents).collect::<Vec<_>>())?;
    let maker = Maker { jellyfin: loader.jellyfin, art };

    if !media.is_empty() {
        let extras = media_extras(conn, user_id, &media)?;
        let mut streams = if loader.with_sources { streams(conn, &media)? } else { HashMap::new() };
        for item in &media_items {
            let Some(extra) = extras.get(&item.id.0) else { continue };
            let mut dto = maker.media(item, extra);
            if loader.with_sources {
                let source = video_source(item, extra, streams.remove(&item.id.0).unwrap_or_default());
                dto.media_streams = Some(source.media_streams.clone());
                dto.media_sources = Some(vec![source]);
            }
            found.insert(dto.id, dto);
        }
    }
    if !shows.is_empty() {
        let extras = show_extras(conn, user_id, &shows)?;
        let watched = watched(conn, user_id, &shows)?;
        for show in queries::shows_by_ids(conn, &shows)? {
            let seasons = watched.get(&show.id.0).map_or(&[][..], Vec::as_slice);
            let total = seasons.iter().fold(Played::default(), |acc, (_, season)| Played {
                total: acc.total + season.total,
                played: acc.played + season.played,
            });
            let dto = maker.show(&show, extras.get(&show.id.0), total);
            for (number, count) in seasons {
                let season = maker.season(&show, &dto, *number, *count);
                found.insert(season.id, season);
            }
            found.insert(dto.id, dto);
        }
    }
    if !tracks.is_empty() {
        let sql = format!(
            "SELECT i.id, {LIBRARY_PATH}, i.album_artist_id FROM tracks i JOIN libraries l ON l.id = i.library_id
             WHERE ?1 IS NOT NULL AND i.id IN (SELECT value FROM json_each(?2))"
        );
        let extras: HashMap<i64, TrackExtra> = rows_by_id(conn, &sql, user_id, &tracks, |r| {
            Ok((r.get(0)?, TrackExtra { path: r.get(1)?, album_artist_id: r.get(2)? }))
        })?;
        for track in &track_items {
            let Some(extra) = extras.get(&track.id.0) else { continue };
            let mut dto = maker.track(track, extra);
            if loader.with_sources {
                let source = audio_source(track, extra);
                dto.media_streams = Some(source.media_streams.clone());
                dto.media_sources = Some(vec![source]);
            }
            found.insert(dto.id, dto);
        }
    }
    if !albums.is_empty() {
        let sql = "SELECT id, added_at FROM albums WHERE ?1 IS NOT NULL AND id IN (SELECT value FROM json_each(?2))";
        let added: HashMap<i64, String> = rows_by_id(conn, sql, user_id, &albums, |r| Ok((r.get(0)?, r.get(1)?)))?;
        let heard = heard(conn, user_id, &albums)?;
        for album in queries::albums_by_ids(conn, &albums)? {
            let id = album.id.0;
            let dto = maker.album(&album, added.get(&id), heard.get(&id).copied().unwrap_or_default());
            found.insert(dto.id, dto);
        }
    }
    for artist in queries::artists_by_ids(conn, &artists)? {
        let dto = maker.artist(&artist);
        found.insert(dto.id, dto);
    }
    if ids.iter().any(|id| matches!(id, ItemId::Playlist(_))) {
        found.extend(queries::playlists(conn, user_id)?.iter().map(|p| maker.playlist(p)).map(|dto| (dto.id, dto)));
    }
    if ids.iter().any(|id| matches!(id, ItemId::Library(_) | ItemId::RootFolder)) {
        let libraries = libraries(conn, &maker)?;
        let root = maker.root(libraries.len());
        found.extend(libraries.into_iter().chain([root]).map(|dto| (dto.id, dto)));
    }
    if ids.iter().any(|id| matches!(id, ItemId::Genre(_))) {
        for (music, video, kind) in [(false, true, "Genre"), (true, false, "MusicGenre")] {
            let names = super::catalog::genres(conn, None, music, video)?;
            for dto in names.into_iter().map(|name| maker.genre(name, kind)) {
                found.entry(dto.id).or_insert(dto);
            }
        }
    }
    // An id may occur more than once.
    Ok(ids.iter().filter_map(|id| found.get(id).cloned()).collect())
}

pub fn load_one(loader: &Loader<'_>, id: ItemId) -> ApiResult<BaseItem> {
    load(loader, &[id])?.pop().ok_or_else(|| ApiError::not_found("Item"))
}

/// All genres as items, for the lists of genres.
pub fn genre_items(jellyfin: &Jellyfin, names: Vec<String>, music: bool) -> Vec<BaseItem> {
    let maker = Maker { jellyfin, art: HashMap::new() };
    names.into_iter().map(|name| maker.genre(name, if music { "MusicGenre" } else { "Genre" })).collect()
}

/// The libraries, which Jellyfin calls views.
pub fn views(conn: &Connection, jellyfin: &Jellyfin) -> ApiResult<Vec<BaseItem>> {
    libraries(conn, &Maker { jellyfin, art: HashMap::new() })
}

fn libraries(conn: &Connection, maker: &Maker<'_>) -> ApiResult<Vec<BaseItem>> {
    // Counts what is directly below a library: films, shows or albums.
    let mut stmt = conn.prepare_cached(
        "SELECT l.id, l.name, l.kind, l.created_at, CASE l.kind
             WHEN 'movies' THEN (SELECT count(*) FROM media_items m WHERE m.library_id = l.id AND m.kind = 'movie')
             WHEN 'tv' THEN (SELECT count(*) FROM shows s WHERE s.library_id = l.id)
             ELSE (SELECT count(*) FROM albums a WHERE a.library_id = l.id) END
         FROM libraries l ORDER BY l.id",
    )?;
    let rows = stmt.query_map([], |r| {
        let kind: String = r.get(2)?;
        let collection_type = match kind.as_str() {
            "tv" => "tvshows",
            "music" => "music",
            _ => "movies",
        };
        let id = ItemId::Library(r.get(0)?);
        let name: String = r.get(1)?;
        Ok(BaseItem {
            sort_name: Some(name.clone()),
            date_created: Some(date(&r.get::<_, String>(3)?)),
            child_count: Some(r.get(4)?),
            collection_type: Some(collection_type),
            parent_id: Some(ItemId::RootFolder),
            ..maker.folder(id, name, "CollectionFolder")
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn media_extras(conn: &Connection, user_id: i64, ids: &[i64]) -> ApiResult<HashMap<i64, MediaExtra>> {
    let sql = format!(
        "SELECT i.id, {LIBRARY_PATH}, i.pix_fmt, i.tmdb_id, p.updated_at
         FROM media_items i JOIN libraries l ON l.id = i.library_id
         LEFT JOIN media_progress p ON p.media_id = i.id AND p.user_id = ?1
         WHERE i.id IN (SELECT value FROM json_each(?2))"
    );
    rows_by_id(conn, &sql, user_id, ids, |r| {
        let extra = MediaExtra { path: r.get(1)?, pix_fmt: r.get(2)?, tmdb_id: r.get(3)?, last_played: r.get(4)? };
        Ok((r.get(0)?, extra))
    })
}

/// TMDB id, age rating and sort title of shows.
type ShowExtra = (Option<i64>, Option<String>, String);

fn show_extras(conn: &Connection, user_id: i64, ids: &[i64]) -> ApiResult<HashMap<i64, ShowExtra>> {
    let sql = "SELECT id, tmdb_id, content_rating, sort_title FROM shows
         WHERE ?1 IS NOT NULL AND id IN (SELECT value FROM json_each(?2))";
    rows_by_id(conn, sql, user_id, ids, |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))
}

/// The seasons of each show, by number.
fn watched(conn: &Connection, user_id: i64, shows: &[i64]) -> ApiResult<HashMap<i64, Vec<(i64, Played)>>> {
    let sql = "SELECT m.show_id, coalesce(m.season_number, 0), count(*), coalesce(sum(p.completed), 0)
         FROM media_items m LEFT JOIN media_progress p ON p.media_id = m.id AND p.user_id = ?1
         WHERE m.show_id IN (SELECT value FROM json_each(?2)) GROUP BY 1, 2";
    let mut stmt = conn.prepare_cached(sql)?;
    let mut found: HashMap<i64, Vec<(i64, Played)>> = HashMap::new();
    let mut rows = stmt.query(params![user_id, serde_json::to_string(shows)?])?;
    while let Some(r) = rows.next()? {
        let count = Played { total: r.get(2)?, played: r.get(3)? };
        found.entry(r.get(0)?).or_default().push((r.get(1)?, count));
    }
    Ok(found)
}

/// How many tracks each album has, and how many of them the user has heard.
fn heard(conn: &Connection, user_id: i64, albums: &[i64]) -> ApiResult<HashMap<i64, Played>> {
    let sql = "SELECT t.album_id, count(*), count(p.track_id) FROM tracks t
         LEFT JOIN track_plays p ON p.track_id = t.id AND p.user_id = ?1 AND p.play_count > 0
         WHERE t.album_id IN (SELECT value FROM json_each(?2)) GROUP BY 1";
    rows_by_id(conn, sql, user_id, albums, |r| Ok((r.get(0)?, Played { total: r.get(1)?, played: r.get(2)? })))
}

fn streams(conn: &Connection, ids: &[i64]) -> ApiResult<HashMap<i64, Vec<Stream>>> {
    let mut stmt = conn.prepare_cached(
        "SELECT media_id, stream_index, kind, codec, language, title, channels, external FROM media_streams
         WHERE media_id IN (SELECT value FROM json_each(?1)) ORDER BY media_id, stream_index",
    )?;
    let rows = stmt.query_map([serde_json::to_string(ids)?], |r| {
        let kind = match r.get::<_, String>(2)?.as_str() {
            "video" => StreamKind::Video,
            "audio" => StreamKind::Audio,
            _ => StreamKind::Subtitle,
        };
        let stream = MediaStream {
            index: r.get(1)?,
            kind,
            codec: r.get(3)?,
            language: r.get(4)?,
            title: r.get(5)?,
            channels: r.get(6)?,
            is_external: r.get(7)?,
            ..MediaStream::default()
        };
        Ok((r.get::<_, i64>(0)?, stream))
    })?;
    let mut found: HashMap<i64, Vec<Stream>> = HashMap::new();
    for row in rows {
        let (id, mut stream) = row?;
        let known = found.entry(id).or_default();
        // The first track of a kind is what plays when nobody chooses.
        stream.is_default = stream.kind != StreamKind::Subtitle && known.iter().all(|s| s.r#type != type_of(&stream));
        let title = stream.title.as_deref().unwrap_or_default().to_lowercase();
        stream.is_forced = stream.kind == StreamKind::Subtitle && title.contains("forced");
        stream.is_hearing_impaired = title.contains("sdh") || title.contains("hearing impaired");
        known.push(stream_dto(stream));
    }
    Ok(found)
}

fn type_of(stream: &MediaStream) -> &'static str {
    match stream.kind {
        StreamKind::Audio => Stream::AUDIO,
        StreamKind::Subtitle => Stream::SUBTITLE,
        _ => Stream::VIDEO,
    }
}

fn stream_dto(stream: MediaStream) -> Stream {
    let codec = stream.codec.clone().unwrap_or_default();
    let is_text = stream.kind == StreamKind::Subtitle && subtitles::is_text_codec(&codec);
    let channel_layout = match stream.channels {
        Some(1) => Some("mono"),
        Some(2) => Some("stereo"),
        Some(6) => Some("5.1"),
        Some(8) => Some("7.1"),
        _ => None,
    };
    let is_video = stream.kind == StreamKind::Video;
    let is_hdr = stream.color_transfer.is_some();
    Stream {
        display_title: stream.display_title(),
        r#type: type_of(&stream),
        video_range: match is_video {
            false => "Unknown",
            true if is_hdr => "HDR",
            true => "SDR",
        },
        video_range_type: match is_video {
            false => "Unknown",
            true if is_hdr => "HDR10",
            true => "SDR",
        },
        audio_spatial_format: "None",
        channel_layout,
        bit_depth: stream.bit_depth.map(i64::from),
        bit_rate: stream.bitrate.and_then(|rate| i64::try_from(rate).ok()),
        channels: stream.channels.map(i64::from),
        sample_rate: stream.sample_rate.map(i64::from),
        is_default: stream.is_default,
        is_forced: stream.is_forced,
        is_hearing_impaired: stream.is_hearing_impaired,
        width: stream.width.map(i64::from),
        height: stream.height.map(i64::from),
        index: stream.index.into(),
        is_external: stream.is_external,
        is_text_subtitle_stream: is_text,
        supports_external_stream: is_text,
        language: stream.language,
        title: stream.title,
        pixel_format: stream.pixel_format,
        codec,
        ..Stream::default()
    }
}

fn source(id: ItemId, path: &str, container: &str, size: i64, runtime_sec: f64) -> MediaSource {
    MediaSource {
        protocol: "File",
        id,
        path: path.to_owned(),
        r#type: "Default",
        container: container.to_owned(),
        size,
        name: parser::split_ext(path.rsplit('/').next().unwrap_or(path)).0.to_owned(),
        etag: format!("{size:x}"),
        run_time_ticks: (runtime_sec > 0.0).then(|| ticks(runtime_sec)),
        bitrate: (runtime_sec > 0.0).then_some((size as f64 * 8.0 / runtime_sec) as i64),
        // What the client can play is decided in `PlaybackInfo`. Until then, the file is there.
        supports_direct_play: true,
        supports_direct_stream: true,
        supports_probing: true,
        transcoding_sub_protocol: "http",
        ..MediaSource::default()
    }
}

fn video_source(item: &MediaItem, extra: &MediaExtra, mut streams: Vec<Stream>) -> MediaSource {
    let container = item.container.as_deref().unwrap_or_default();
    let source = source(media_id(item), &extra.path, container, item.file_size, item.runtime_sec);
    let size = |value: Option<i64>| value.and_then(|v| u32::try_from(v).ok());
    for stream in streams.iter_mut().filter(|s| s.r#type == Stream::VIDEO) {
        let pix_fmt = extra.pix_fmt.clone();
        *stream = stream_dto(MediaStream {
            index: u32::try_from(stream.index).unwrap_or(0),
            kind: StreamKind::Video,
            codec: Some(std::mem::take(&mut stream.codec)),
            language: stream.language.take(),
            title: stream.title.take(),
            is_default: stream.is_default,
            width: size(item.width),
            height: size(item.height),
            bit_depth: pix_fmt.as_deref().map(|f| if f.contains("p1") { 10 } else { 8 }),
            pixel_format: pix_fmt,
            bitrate: source.bitrate.and_then(|rate| u64::try_from(rate).ok()),
            color_transfer: item.hdr.then(|| "smpte2084".into()),
            ..MediaStream::default()
        });
    }
    let first_audio = streams.iter().find(|s| s.r#type == Stream::AUDIO).map(|s| s.index);
    let forced = streams.iter().find(|s| s.r#type == Stream::SUBTITLE && s.is_forced).map(|s| s.index);
    MediaSource {
        video_type: Some("VideoFile"),
        default_audio_stream_index: first_audio,
        default_subtitle_stream_index: forced,
        media_streams: streams,
        ..source
    }
}

fn audio_source(track: &Track, extra: &TrackExtra) -> MediaSource {
    let id = ItemId::Track(track.id.0);
    let container = parser::split_ext(&extra.path).1;
    let stream = stream_dto(MediaStream {
        kind: StreamKind::Audio,
        codec: Some(track.codec.clone()),
        is_default: true,
        channels: track.channels.and_then(|c| u32::try_from(c).ok()),
        sample_rate: track.sample_rate.and_then(|r| u32::try_from(r).ok()),
        bitrate: track.bitrate_kbps.and_then(|r| u64::try_from(r * 1000).ok()),
        ..MediaStream::default()
    });
    MediaSource {
        default_audio_stream_index: Some(0),
        media_streams: vec![stream],
        ..source(id, &extra.path, &container, track.file_size, track.duration_sec)
    }
}

fn media_id(item: &MediaItem) -> ItemId {
    if item.kind == "episode" { ItemId::Episode(item.id.0) } else { ItemId::Movie(item.id.0) }
}

struct Maker<'a> {
    jellyfin: &'a Jellyfin,
    art: HashMap<ItemId, Art>,
}

impl Maker<'_> {
    fn base(&self, id: ItemId, name: String, r#type: &'static str) -> BaseItem {
        let art = self.art.get(&id).cloned().unwrap_or_default();
        let tag = |hash: Option<String>| hash.map(|hash| self.jellyfin.tags.tag(&hash));
        let images = [("Primary", tag(art.primary)), ("Thumb", tag(art.thumb))];
        BaseItem {
            name,
            server_id: self.jellyfin.server_id.clone(),
            id,
            r#type,
            media_type: "Unknown",
            location_type: "FileSystem",
            play_access: "Full",
            image_tags: images.into_iter().filter_map(|(kind, tag)| Some((kind, tag?))).collect(),
            backdrop_image_tags: tag(art.backdrop).into_iter().collect(),
            user_data: UserData { key: id.to_string(), item_id: id, ..UserData::default() },
            ..BaseItem::default()
        }
    }

    fn folder(&self, id: ItemId, name: String, r#type: &'static str) -> BaseItem {
        BaseItem { is_folder: true, ..self.base(id, name, r#type) }
    }

    fn kind(&self, id: ItemId, name: String) -> BaseItem {
        let kind = Kind::of(id).expect("only called for items that have a kind");
        BaseItem {
            media_type: kind.media_type(),
            is_folder: kind.is_folder(),
            can_download: !kind.is_folder(),
            ..self.base(id, name, kind.as_str())
        }
    }

    fn primary_tag(&self, id: ItemId) -> Option<String> {
        self.art.get(&id)?.primary.as_ref().map(|hash| self.jellyfin.tags.tag(hash))
    }

    fn root(&self, libraries: usize) -> BaseItem {
        BaseItem {
            child_count: i64::try_from(libraries).ok(),
            ..self.folder(ItemId::RootFolder, "Media Folders".into(), "UserRootFolder")
        }
    }

    fn genre(&self, name: String, r#type: &'static str) -> BaseItem {
        BaseItem { sort_name: Some(name.clone()), ..self.folder(ItemId::genre(&name), name, r#type) }
    }

    fn media(&self, item: &MediaItem, extra: &MediaExtra) -> BaseItem {
        let base = self.kind(media_id(item), item.title.clone());
        let started = item.progress_sec > 0.0 && !item.completed;
        let user_data = UserData {
            played_percentage: (started && item.runtime_sec > 0.0)
                .then(|| (item.progress_sec / item.runtime_sec * 100.0).min(100.0)),
            // A finished film starts from the beginning.
            playback_position_ticks: if started { ticks(item.progress_sec) } else { 0 },
            play_count: item.completed.into(),
            is_favorite: item.favorite,
            last_played_date: extra.last_played.as_deref().map(date),
            played: item.completed,
            ..base.user_data.clone()
        };
        let show = item.show_id.map(|show| ItemId::Show(show.0));
        let season = item.show_id.map(|show| season_of(show, item.season_number));
        let show_backdrop = show.and_then(|id| self.art.get(&id)?.backdrop.as_ref());
        BaseItem {
            sort_name: Some(item.sort_title.clone()),
            date_created: Some(date(&item.added_at)),
            premiere_date: item.year.map(date_of_year),
            production_year: item.year,
            overview: item.overview.clone(),
            taglines: item.tagline.clone().into_iter().collect(),
            genre_items: item.genres.iter().map(NameId::genre).collect(),
            genres: item.genres.clone(),
            provider_ids: tmdb(extra.tmdb_id),
            community_rating: item.rating,
            official_rating: item.content_rating.clone(),
            run_time_ticks: (item.runtime_sec > 0.0).then(|| ticks(item.runtime_sec)),
            index_number: item.episode_number,
            parent_index_number: show.and(Some(item.season_number.unwrap_or(0))),
            parent_id: season.or(Some(ItemId::Library(item.library_id.0))),
            series_id: show,
            series_name: item.show_title.clone(),
            series_primary_image_tag: show.and_then(|id| self.primary_tag(id)),
            season_id: season,
            season_name: season.map(|_| season_name(item.season_number.unwrap_or(0))),
            parent_backdrop_image_tags: show_backdrop.map(|hash| vec![self.jellyfin.tags.tag(hash)]),
            parent_backdrop_item_id: show_backdrop.and(show),
            primary_image_aspect_ratio: Some(if show.is_some() { 16.0 / 9.0 } else { 2.0 / 3.0 }),
            container: item.container.clone(),
            path: Some(extra.path.clone()),
            width: item.width,
            height: item.height,
            is_hd: item.width.map(|width| width >= 1200),
            video_type: Some("VideoFile"),
            user_data,
            ..base
        }
    }

    fn show(&self, show: &ShowSummary, extra: Option<&ShowExtra>, watched: Played) -> BaseItem {
        let base = self.kind(ItemId::Show(show.id.0), show.title.clone());
        let (tmdb_id, rating, sort_title) = extra.cloned().unwrap_or_default();
        BaseItem {
            sort_name: Some(sort_title).filter(|title| !title.is_empty()),
            date_created: Some(date(&show.added_at)),
            premiere_date: show.year.map(date_of_year),
            production_year: show.year,
            overview: show.overview.clone(),
            genre_items: show.genres.iter().map(NameId::genre).collect(),
            genres: show.genres.clone(),
            provider_ids: tmdb(tmdb_id),
            community_rating: show.rating,
            official_rating: rating,
            parent_id: Some(ItemId::Library(show.library_id.0)),
            child_count: Some(show.season_count),
            recursive_item_count: Some(show.episode_count),
            primary_image_aspect_ratio: Some(2.0 / 3.0),
            user_data: folder_user_data(&base, watched),
            ..base
        }
    }

    fn season(&self, show: &ShowSummary, series: &BaseItem, number: i64, watched: Played) -> BaseItem {
        let base = self.kind(season_of(show.id, Some(number)), season_name(number));
        BaseItem {
            sort_name: Some(format!("{number:04}")),
            production_year: series.production_year,
            official_rating: series.official_rating.clone(),
            index_number: Some(number),
            parent_id: Some(series.id),
            series_id: Some(series.id),
            series_name: Some(series.name.clone()),
            series_primary_image_tag: self.primary_tag(series.id).or_else(|| self.primary_tag(base.id)),
            parent_backdrop_item_id: (!base.backdrop_image_tags.is_empty()).then_some(series.id),
            parent_backdrop_image_tags: Some(base.backdrop_image_tags.clone()).filter(|tags| !tags.is_empty()),
            child_count: Some(watched.total),
            recursive_item_count: Some(watched.total),
            primary_image_aspect_ratio: Some(2.0 / 3.0),
            user_data: folder_user_data(&base, watched),
            ..base
        }
    }

    fn artist(&self, artist: &Artist) -> BaseItem {
        BaseItem {
            sort_name: Some(artist.name.clone()),
            child_count: Some(artist.album_count),
            recursive_item_count: Some(artist.track_count),
            primary_image_aspect_ratio: Some(1.0),
            ..self.kind(ItemId::Artist(artist.id.0), artist.name.clone())
        }
    }

    fn album(&self, album: &Album, added_at: Option<&String>, heard: Played) -> BaseItem {
        let base = self.kind(ItemId::Album(album.id.0), album.title.clone());
        let artist = NameId { name: album.artist.clone(), id: ItemId::Artist(album.artist_id.0) };
        BaseItem {
            sort_name: Some(album.title.clone()),
            date_created: added_at.map(|at| date(at)),
            premiere_date: album.year.map(date_of_year),
            production_year: album.year,
            genre_items: album.genre.iter().map(NameId::genre).collect(),
            genres: album.genre.clone().into_iter().collect(),
            run_time_ticks: Some(ticks(album.duration_sec)),
            parent_id: Some(artist.id),
            album_artist: Some(album.artist.clone()),
            artists: Some(vec![album.artist.clone()]),
            artist_items: Some(vec![artist.clone()]),
            album_artists: Some(vec![artist]),
            child_count: Some(album.track_count),
            recursive_item_count: Some(album.track_count),
            primary_image_aspect_ratio: Some(1.0),
            user_data: folder_user_data(&base, heard),
            ..base
        }
    }

    fn track(&self, track: &Track, extra: &TrackExtra) -> BaseItem {
        let base = self.kind(ItemId::Track(track.id.0), track.title.clone());
        let album = ItemId::Album(track.album_id.0);
        BaseItem {
            sort_name: Some(track.title.clone()),
            date_created: Some(date(&track.added_at)),
            premiere_date: track.year.map(date_of_year),
            production_year: track.year,
            genre_items: track.genre.iter().map(NameId::genre).collect(),
            genres: track.genre.clone().into_iter().collect(),
            run_time_ticks: Some(ticks(track.duration_sec)),
            index_number: track.track_number,
            parent_index_number: track.disc_number,
            parent_id: Some(album),
            album: Some(track.album.clone()),
            album_id: Some(album),
            album_primary_image_tag: self.primary_tag(album),
            album_artist: Some(track.album_artist.clone()),
            album_artists: Some(vec![NameId {
                name: track.album_artist.clone(),
                id: ItemId::Artist(extra.album_artist_id),
            }]),
            artists: Some(vec![track.artist.clone()]),
            artist_items: Some(vec![NameId { name: track.artist.clone(), id: ItemId::Artist(track.artist_id.0) }]),
            primary_image_aspect_ratio: Some(1.0),
            container: Some(parser::split_ext(&extra.path).1),
            path: Some(extra.path.clone()),
            user_data: UserData {
                play_count: track.play_count,
                played: track.play_count > 0,
                is_favorite: track.favorite,
                ..base.user_data.clone()
            },
            ..base
        }
    }

    fn playlist(&self, playlist: &Playlist) -> BaseItem {
        BaseItem {
            sort_name: Some(playlist.name.clone()),
            date_created: Some(date(&playlist.created_at)),
            overview: playlist.description.clone(),
            run_time_ticks: Some(ticks(playlist.duration_sec)),
            child_count: Some(playlist.track_count),
            recursive_item_count: Some(playlist.track_count),
            ..self.kind(ItemId::Playlist(playlist.id.0), playlist.name.clone())
        }
    }
}

fn folder_user_data(base: &BaseItem, count: Played) -> UserData {
    let Played { total, played } = count;
    UserData {
        unplayed_item_count: Some(total - played),
        played_percentage: (total > 0).then_some(played as f64 / total as f64 * 100.0),
        played: total > 0 && played == total,
        ..base.user_data.clone()
    }
}

/// What can be played below an item: itself, the episodes of a show or season, or the tracks
/// of an album. Other items cannot be marked as played.
pub fn playable(conn: &Connection, id: ItemId) -> ApiResult<Vec<ItemId>> {
    let ids = |sql: &str, id: i64, season: Option<i32>, kind: fn(i64) -> ItemId| -> ApiResult<Vec<ItemId>> {
        Ok(queries::id_list(conn, sql, (id, season))?.into_iter().map(kind).collect())
    };
    let found = match id {
        ItemId::Movie(_) | ItemId::Episode(_) => {
            media_row(conn, id)?;
            vec![id]
        }
        ItemId::Track(_) => vec![id],
        ItemId::Show(show_id) => ids(EPISODES, show_id, None, ItemId::Episode)?,
        ItemId::Season { show_id, season_number } => ids(EPISODES, show_id, Some(season_number), ItemId::Episode)?,
        ItemId::Album(id) => ids("SELECT id FROM tracks WHERE album_id = ?1 AND ?2 IS NULL", id, None, ItemId::Track)?,
        _ => return Err(ApiError::bad_request("This kind of item cannot be marked as played")),
    };
    if found.is_empty() { Err(ApiError::not_found("Item")) } else { Ok(found) }
}

const EPISODES: &str =
    "SELECT id FROM media_items WHERE show_id = ?1 AND (?2 IS NULL OR coalesce(season_number, 0) = ?2)
     ORDER BY season_number, episode_number, id";

/// The row behind an id of a film or an episode, provided it is of that kind.
pub fn media_row(conn: &Connection, id: ItemId) -> ApiResult<Id> {
    let (row, kind) = match id {
        ItemId::Movie(id) => (id, "movie"),
        ItemId::Episode(id) => (id, "episode"),
        _ => return Err(ApiError::not_found("Item")),
    };
    let exists: bool = conn
        .prepare_cached("SELECT EXISTS (SELECT 1 FROM media_items WHERE id = ?1 AND kind = ?2)")?
        .query_row((row, kind), |r| r.get(0))?;
    if exists { Ok(Id(row)) } else { Err(ApiError::not_found("Item")) }
}
