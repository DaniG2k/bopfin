//! Read queries shared by the API handlers. Lists are always fetched with a single
//! statement, no matter how many rows they have.

use std::collections::HashMap;

use rusqlite::{Connection, Params, Row, ToSql, types::Value};
use serde_json::from_str;

use crate::{
    error::{ApiError, ApiResult, OrNotFound},
    models::{Album, Artist, Id, MediaItem, MediaStreamInfo, Page, Playlist, ShowId, ShowSummary, Track},
};

/// Builds a `WHERE` clause with bound parameters. `?1` is always the current user.
pub struct Filter {
    clauses: Vec<String>,
    args: Vec<Value>,
}

impl From<Id> for Value {
    fn from(id: Id) -> Self {
        Self::Integer(id.0)
    }
}

impl From<ShowId> for Value {
    fn from(id: ShowId) -> Self {
        Self::Integer(id.0)
    }
}

impl Filter {
    pub fn new(user_id: i64) -> Self {
        // Referencing ?1 keeps the parameter count right when nothing else uses it.
        Self { clauses: vec!["?1 IS NOT NULL".into()], args: vec![user_id.into()] }
    }

    pub fn bind(&mut self, value: impl Into<Value>) -> String {
        self.args.push(value.into());
        format!("?{}", self.args.len())
    }

    pub fn push(&mut self, clause: impl Into<String>) {
        self.clauses.push(clause.into());
    }

    /// `column = value`, unless the value is absent.
    pub fn eq<T: Into<Value>>(&mut self, column: &str, value: Option<T>)
    where
        Value: From<T>,
    {
        if let Some(value) = value {
            let arg = self.bind(value);
            self.push(format!("{column} = {arg}"));
        }
    }

    /// Tracks by an artist, or on one of their albums.
    pub fn artist(&mut self, artist: Option<Id>) {
        if let Some(artist) = artist {
            let arg = self.bind(artist);
            self.push(format!("(t.artist_id = {arg} OR t.album_artist_id = {arg})"));
        }
    }

    /// Full-text search. Text without a single searchable character matches nothing.
    pub fn search(&mut self, id_column: &str, fts: &str, text: Option<&str>) {
        let Some(text) = text.filter(|t| !t.trim().is_empty()) else { return };
        match crate::db::fts_query(text) {
            Some(query) => {
                let arg = self.bind(query);
                self.push(format!("{id_column} IN (SELECT rowid FROM {fts} WHERE {fts} MATCH {arg})"));
            }
            None => self.push("0"),
        }
    }

    /// Items whose JSON array of genres contains `genre`.
    pub fn genre(&mut self, column: &str, genre: Option<&str>) {
        if let Some(genre) = genre {
            let arg = self.bind(genre.to_owned());
            self.push(format!("EXISTS (SELECT 1 FROM json_each({column}) WHERE value = {arg} COLLATE NOCASE)"));
        }
    }

    pub fn where_sql(&self) -> String {
        format!("WHERE {}", self.clauses.join(" AND "))
    }

    /// The clauses so far, for one part of a compound query. The next part starts without any,
    /// but shares the arguments.
    pub fn take_where(&mut self) -> String {
        let sql = self.where_sql();
        self.clauses.truncate(1);
        sql
    }

    pub fn params(&self) -> impl Params + '_ {
        rusqlite::params_from_iter(self.args.iter())
    }
}

/// Runs a filtered, sorted and paged query plus the matching count.
fn page<T>(
    conn: &Connection,
    select: &str,
    count_from: &str,
    mut filter: Filter,
    order: &str,
    (limit, offset): (usize, usize),
    map: fn(&Row<'_>) -> rusqlite::Result<T>,
) -> ApiResult<Page<T>> {
    let where_sql = filter.where_sql();
    let total = conn
        .prepare_cached(&format!("SELECT count(*) FROM {count_from} {where_sql}"))?
        .query_row(filter.params(), |r| r.get(0))?;
    let limit = filter.bind(i64::try_from(limit)?);
    let offset = filter.bind(i64::try_from(offset)?);
    let items = conn
        .prepare_cached(&format!("{select} {where_sql} ORDER BY {order} LIMIT {limit} OFFSET {offset}"))?
        .query_map(filter.params(), map)?
        .collect::<Result<_, _>>()?;
    Ok(Page { items, total })
}

/// Loads rows by id in the order of `ids`, skipping ids that no longer exist.
fn by_ids<T: Clone>(
    conn: &Connection,
    select: &str,
    id_column: &str,
    user_id: i64,
    ids: &[i64],
    map: fn(&Row<'_>) -> rusqlite::Result<T>,
    id_of: fn(&T) -> i64,
) -> ApiResult<Vec<T>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut found: HashMap<i64, T> = conn
        .prepare_cached(&format!("{select} WHERE ?1 IS NOT NULL AND {id_column} IN (SELECT value FROM json_each(?2))"))?
        .query_map((user_id, serde_json::to_string(ids)?), |r| map(r).map(|item| (id_of(&item), item)))?
        .collect::<Result<_, _>>()?;
    Ok(ids.iter().filter_map(|id| found.remove(id)).collect())
}

fn all<T>(
    conn: &Connection,
    sql: &str,
    params: impl Params,
    map: fn(&Row<'_>) -> rusqlite::Result<T>,
) -> ApiResult<Vec<T>> {
    Ok(conn.prepare_cached(sql)?.query_map(params, map)?.collect::<Result<_, _>>()?)
}

fn art_url(kind: &str, id: impl std::fmt::Display, hash: Option<String>) -> Option<String> {
    // The version makes it safe for browsers to cache artwork indefinitely.
    let hash = hash?;
    Some(format!("/api/v1/art/{kind}/{id}?v={}", hash.get(..12).unwrap_or(&hash)))
}

// --- Movies and episodes ------------------------------------------------------------

/// Which image stands in for each kind of artwork. An extracted frame is better than
/// nothing, but never preferred over a real poster or backdrop.
const POSTER: &str = "coalesce(m.poster_art, s.poster_art, nullif(m.thumb_art, ''))";
const BACKDROP: &str = "coalesce(m.backdrop_art, s.backdrop_art, nullif(m.thumb_art, ''))";
const THUMB: &str = "coalesce(nullif(m.thumb_art, ''), m.backdrop_art, s.backdrop_art)";

fn media_select() -> String {
    format!(
        "SELECT m.id, m.library_id, m.kind, m.title, m.sort_title, m.overview, m.tagline, m.year, m.rating,
             coalesce(m.content_rating, s.content_rating), CASE m.genres WHEN '[]' THEN coalesce(s.genres, '[]') ELSE m.genres END,
             m.runtime_sec, m.width, m.height, m.video_codec, m.audio_codec, m.audio_channels, m.container, m.hdr,
             m.file_size, {POSTER}, {BACKDROP}, {THUMB}, m.show_id, s.title, m.season_number, m.episode_number,
             coalesce(p.position_sec, 0.0), coalesce(p.completed, 0), f.media_id IS NOT NULL, m.added_at
         FROM media_items m
         LEFT JOIN shows s ON s.id = m.show_id
         LEFT JOIN media_progress p ON p.media_id = m.id AND p.user_id = ?1
         LEFT JOIN media_favorites f ON f.media_id = m.id AND f.user_id = ?1"
    )
}

fn media_row(r: &Row<'_>) -> rusqlite::Result<MediaItem> {
    let id: Id = r.get(0)?;
    Ok(MediaItem {
        id,
        library_id: r.get(1)?,
        kind: r.get(2)?,
        title: r.get(3)?,
        sort_title: r.get(4)?,
        overview: r.get(5)?,
        tagline: r.get(6)?,
        year: r.get(7)?,
        rating: r.get(8)?,
        content_rating: r.get(9)?,
        genres: from_str(&r.get::<_, String>(10)?).unwrap_or_default(),
        runtime_sec: r.get(11)?,
        width: r.get(12)?,
        height: r.get(13)?,
        video_codec: r.get(14)?,
        audio_codec: r.get(15)?,
        audio_channels: r.get(16)?,
        container: r.get(17)?,
        hdr: r.get(18)?,
        file_size: r.get(19)?,
        poster_url: art_url("poster", id, r.get(20)?),
        backdrop_url: art_url("backdrop", id, r.get(21)?),
        thumb_url: art_url("thumb", id, r.get(22)?),
        show_id: r.get(23)?,
        show_title: r.get(24)?,
        season_number: r.get(25)?,
        episode_number: r.get(26)?,
        progress_sec: r.get(27)?,
        completed: r.get(28)?,
        favorite: r.get(29)?,
        added_at: r.get(30)?,
    })
}

pub fn media_by_ids(conn: &Connection, user_id: i64, ids: &[i64]) -> ApiResult<Vec<MediaItem>> {
    by_ids(conn, &media_select(), "m.id", user_id, ids, media_row, |m| m.id.0)
}

pub fn media_page(conn: &Connection, filter: Filter, order: &str, range: (usize, usize)) -> ApiResult<Page<MediaItem>> {
    page(conn, &media_select(), "media_items m", filter, order, range, media_row)
}

pub fn episodes(conn: &Connection, user_id: i64, show: ShowId) -> ApiResult<Vec<MediaItem>> {
    let sql = format!(
        "{} WHERE m.show_id = ?2 ORDER BY m.season_number, m.episode_number IS NULL, m.episode_number, m.sort_title, m.id",
        media_select()
    );
    all(conn, &sql, (user_id, show), media_row)
}

pub fn streams(conn: &Connection, media_id: Id) -> ApiResult<Vec<MediaStreamInfo>> {
    all(
        conn,
        "SELECT stream_index, kind, codec, language, title, channels, external FROM media_streams
         WHERE media_id = ?1 ORDER BY stream_index",
        [media_id],
        |r| {
            Ok(MediaStreamInfo {
                index: r.get(0)?,
                kind: r.get(1)?,
                codec: r.get(2)?,
                language: r.get(3)?,
                title: r.get(4)?,
                channels: r.get(5)?,
                external: r.get(6)?,
            })
        },
    )
}

/// A single column of ids, as input for [`media_by_ids`] and friends.
pub fn id_list(conn: &Connection, sql: &str, params: impl Params) -> ApiResult<Vec<i64>> {
    all(conn, sql, params, |r| r.get(0))
}

/// The episode that follows `?1` in its show.
pub const NEXT_EPISODE: &str = "SELECT n.id FROM media_items m JOIN media_items n ON n.show_id = m.show_id
     WHERE m.id = ?1 AND (n.season_number, n.episode_number) > (m.season_number, m.episode_number)
     ORDER BY n.season_number, n.episode_number, n.id LIMIT 1";

/// Started movies, plus for each show the episode to continue with: the one in progress
/// or, if the last watched one was finished, the one after it.
pub const CONTINUE_WATCHING: &str = "
    WITH recent AS (
        SELECT m.id, m.show_id, m.season_number s, m.episode_number e, p.completed, p.position_sec, p.updated_at,
               row_number() OVER (PARTITION BY coalesce(m.show_id, -m.id)
                                  ORDER BY p.updated_at DESC, m.season_number DESC, m.episode_number DESC) rank
        FROM media_progress p JOIN media_items m ON m.id = p.media_id
        WHERE p.user_id = ?1 AND (p.completed = 1 OR p.position_sec > 0)
    ), candidates AS (
        SELECT CASE WHEN completed = 0 THEN id ELSE (
                   SELECT n.id FROM media_items n
                   WHERE n.show_id = recent.show_id AND (n.season_number, n.episode_number) > (recent.s, recent.e)
                       AND NOT EXISTS (SELECT 1 FROM media_progress d
                                       WHERE d.user_id = ?1 AND d.media_id = n.id AND d.completed = 1)
                   ORDER BY n.season_number, n.episode_number, n.id LIMIT 1) END id,
               updated_at
        FROM recent WHERE rank = 1
    )
    SELECT id FROM candidates WHERE id IS NOT NULL ORDER BY updated_at DESC, id DESC LIMIT ?2";

/// Movies that share most genres with the movie `?1`.
pub const SIMILAR_MOVIES: &str = "SELECT o.id FROM media_items o, json_each(o.genres) g
     WHERE o.kind = 'movie' AND o.id != ?1 AND g.value IN (
         SELECT value FROM media_items m, json_each(m.genres) WHERE m.id = ?1 AND m.kind = 'movie')
     GROUP BY o.id ORDER BY count(*) DESC, o.rating DESC, o.id LIMIT ?2";

// --- Shows --------------------------------------------------------------------------

const SHOW_SELECT: &str = "SELECT s.id, s.library_id, s.title, s.year, s.overview, s.rating, s.genres,
         (SELECT count(DISTINCT m.season_number) FROM media_items m WHERE m.show_id = s.id),
         (SELECT count(*) FROM media_items m WHERE m.show_id = s.id),
         s.poster_art, s.backdrop_art,
         coalesce((SELECT max(m.added_at) FROM media_items m WHERE m.show_id = s.id), s.added_at) AS latest
     FROM shows s";

fn show_row(r: &Row<'_>) -> rusqlite::Result<ShowSummary> {
    let id: ShowId = r.get(0)?;
    Ok(ShowSummary {
        id,
        library_id: r.get(1)?,
        title: r.get(2)?,
        year: r.get(3)?,
        overview: r.get(4)?,
        rating: r.get(5)?,
        genres: from_str(&r.get::<_, String>(6)?).unwrap_or_default(),
        season_count: r.get(7)?,
        episode_count: r.get(8)?,
        poster_url: art_url("poster", id, r.get(9)?),
        backdrop_url: art_url("backdrop", id, r.get(10)?),
        added_at: r.get(11)?,
    })
}

pub fn shows_page(
    conn: &Connection,
    filter: Filter,
    order: &str,
    range: (usize, usize),
) -> ApiResult<Page<ShowSummary>> {
    page(conn, SHOW_SELECT, "shows s", filter, order, range, show_row)
}

pub fn shows_by_ids(conn: &Connection, ids: &[i64]) -> ApiResult<Vec<ShowSummary>> {
    by_ids(conn, SHOW_SELECT, "s.id", 0, ids, show_row, |s| s.id.0)
}

// --- Music --------------------------------------------------------------------------

/// Condition for tracks (`t`) the current user has marked as favorite.
pub const FAVORITE_TRACK: &str = "EXISTS (SELECT 1 FROM track_favorites f WHERE f.track_id = t.id AND f.user_id = ?1)";

const TRACK_SELECT: &str = "SELECT t.id, t.library_id, t.title, t.artist, t.album_artist, t.artist_id, t.album,
         t.album_id, t.genre, t.year, t.track_number, t.disc_number, t.duration_sec, t.bitrate_kbps, t.sample_rate,
         t.channels, t.codec, t.lossless, t.file_size, a.art_hash, coalesce(y.play_count, 0),
         f.track_id IS NOT NULL, t.added_at
     FROM tracks t
     LEFT JOIN albums a ON a.id = t.album_id
     LEFT JOIN track_plays y ON y.track_id = t.id AND y.user_id = ?1
     LEFT JOIN track_favorites f ON f.track_id = t.id AND f.user_id = ?1";

pub const ALBUM_ORDER: &str =
    "t.disc_number, t.track_number IS NULL, t.track_number, t.sort_title COLLATE NOCASE, t.id";

fn track_row(r: &Row<'_>) -> rusqlite::Result<Track> {
    let album_id: Id = r.get(7)?;
    Ok(Track {
        id: r.get(0)?,
        library_id: r.get(1)?,
        title: r.get(2)?,
        artist: r.get(3)?,
        album_artist: r.get(4)?,
        artist_id: r.get(5)?,
        album: r.get(6)?,
        album_id,
        genre: r.get(8)?,
        year: r.get(9)?,
        track_number: r.get(10)?,
        disc_number: r.get(11)?,
        duration_sec: r.get(12)?,
        bitrate_kbps: r.get(13)?,
        sample_rate: r.get(14)?,
        channels: r.get(15)?,
        codec: r.get(16)?,
        lossless: r.get(17)?,
        file_size: r.get(18)?,
        art_url: art_url("album", album_id, r.get(19)?),
        play_count: r.get(20)?,
        favorite: r.get(21)?,
        added_at: r.get(22)?,
    })
}

pub fn tracks_by_ids(conn: &Connection, user_id: i64, ids: &[i64]) -> ApiResult<Vec<Track>> {
    by_ids(conn, TRACK_SELECT, "t.id", user_id, ids, track_row, |t| t.id.0)
}

pub fn tracks_page(conn: &Connection, filter: Filter, order: &str, range: (usize, usize)) -> ApiResult<Page<Track>> {
    page(conn, TRACK_SELECT, "tracks t", filter, order, range, track_row)
}

/// Every track matching `condition`, where `?2` is `arg`.
pub fn tracks_where(
    conn: &Connection,
    user_id: i64,
    condition: &str,
    arg: impl ToSql,
    order: &str,
) -> ApiResult<Vec<Track>> {
    all(conn, &format!("{TRACK_SELECT} WHERE {condition} ORDER BY {order}"), (user_id, arg), track_row)
}

pub fn playlist_tracks(conn: &Connection, user_id: i64, playlist: Id) -> ApiResult<Vec<Track>> {
    let sql = format!(
        "{TRACK_SELECT} JOIN playlist_items i ON i.track_id = t.id WHERE i.playlist_id = ?2 ORDER BY i.position, i.id"
    );
    all(conn, &sql, (user_id, playlist), track_row)
}

const ALBUM_SELECT: &str =
    "SELECT a.id, a.title, a.artist, a.artist_id, a.year, a.genre, a.track_count, a.duration_sec,
         a.art_hash FROM albums a";

fn album_row(r: &Row<'_>) -> rusqlite::Result<Album> {
    let id: Id = r.get(0)?;
    Ok(Album {
        id,
        title: r.get(1)?,
        artist: r.get(2)?,
        artist_id: r.get(3)?,
        year: r.get(4)?,
        genre: r.get(5)?,
        track_count: r.get(6)?,
        duration_sec: r.get(7)?,
        art_url: art_url("album", id, r.get(8)?),
    })
}

pub fn albums_page(conn: &Connection, filter: Filter, order: &str, range: (usize, usize)) -> ApiResult<Page<Album>> {
    page(conn, ALBUM_SELECT, "albums a", filter, order, range, album_row)
}

pub fn albums_by_ids(conn: &Connection, ids: &[i64]) -> ApiResult<Vec<Album>> {
    by_ids(conn, ALBUM_SELECT, "a.id", 0, ids, album_row, |a| a.id.0)
}

pub fn albums_of_artist(conn: &Connection, artist: Id) -> ApiResult<Vec<Album>> {
    all(
        conn,
        &format!("{ALBUM_SELECT} WHERE a.artist_id = ?1 ORDER BY a.year DESC, a.sort_title, a.id"),
        [artist],
        album_row,
    )
}

const ARTIST_SELECT: &str = "SELECT r.id, r.name, r.album_count, r.track_count, r.art_hash FROM artists r";

fn artist_row(r: &Row<'_>) -> rusqlite::Result<Artist> {
    let id: Id = r.get(0)?;
    Ok(Artist {
        id,
        name: r.get(1)?,
        album_count: r.get(2)?,
        track_count: r.get(3)?,
        art_url: art_url("artist", id, r.get(4)?),
    })
}

pub fn artists_page(conn: &Connection, filter: Filter, order: &str, range: (usize, usize)) -> ApiResult<Page<Artist>> {
    page(conn, ARTIST_SELECT, "artists r", filter, order, range, artist_row)
}

pub fn artists_by_ids(conn: &Connection, ids: &[i64]) -> ApiResult<Vec<Artist>> {
    by_ids(conn, ARTIST_SELECT, "r.id", 0, ids, artist_row, |a| a.id.0)
}

// --- Playlists ----------------------------------------------------------------------

const PLAYLIST_SELECT: &str = "SELECT p.id, p.name, p.description, count(t.id), coalesce(sum(t.duration_sec), 0.0),
         p.created_at, p.updated_at
     FROM playlists p
     LEFT JOIN playlist_items i ON i.playlist_id = p.id LEFT JOIN tracks t ON t.id = i.track_id
     WHERE p.user_id = ?1";

fn playlist_row(r: &Row<'_>) -> rusqlite::Result<Playlist> {
    Ok(Playlist {
        id: r.get(0)?,
        name: r.get(1)?,
        description: r.get(2)?,
        track_count: r.get(3)?,
        duration_sec: r.get(4)?,
        created_at: r.get(5)?,
        updated_at: r.get(6)?,
    })
}

pub fn playlists(conn: &Connection, user_id: i64) -> ApiResult<Vec<Playlist>> {
    all(conn, &format!("{PLAYLIST_SELECT} GROUP BY p.id ORDER BY p.name COLLATE NOCASE, p.id"), [user_id], playlist_row)
}

pub fn playlist(conn: &Connection, user_id: i64, id: Id) -> ApiResult<Playlist> {
    conn.prepare_cached(&format!("{PLAYLIST_SELECT} AND p.id = ?2 GROUP BY p.id"))?
        .query_row((user_id, id), playlist_row)
        .or_not_found("Playlist")
}

/// Playlists are private: one that belongs to somebody else does not exist.
pub fn require_playlist(conn: &Connection, user_id: i64, id: Id) -> ApiResult<()> {
    conn.prepare_cached("SELECT 1 FROM playlists WHERE id = ?1 AND user_id = ?2")?
        .query_row((id, user_id), |_| Ok(()))
        .or_not_found("Playlist")
}

// --- Artwork ------------------------------------------------------------------------

/// Content hash and MIME type of the image behind an artwork URL.
pub fn artwork(conn: &Connection, kind: &str, id: &str) -> ApiResult<(String, String)> {
    let missing = || ApiError::not_found("Artwork");
    let media =
        |expr: &str| format!("SELECT {expr} FROM media_items m LEFT JOIN shows s ON s.id = m.show_id WHERE m.id = ?1");
    let show: Option<ShowId> = id.parse().ok();
    let (sql, id) = match (kind, show) {
        ("poster", Some(show)) => ("SELECT poster_art FROM shows WHERE id = ?1".to_owned(), show.0),
        ("backdrop" | "thumb", Some(show)) => ("SELECT backdrop_art FROM shows WHERE id = ?1".to_owned(), show.0),
        _ => {
            let id: Id = id.parse().map_err(|_| missing())?;
            let sql = match kind {
                "poster" => media(POSTER),
                "backdrop" => media(BACKDROP),
                "thumb" => media(THUMB),
                "album" => "SELECT art_hash FROM albums WHERE id = ?1".to_owned(),
                "artist" => "SELECT art_hash FROM artists WHERE id = ?1".to_owned(),
                _ => return Err(missing()),
            };
            (sql, id.0)
        }
    };
    conn.prepare_cached(&format!("SELECT hash, mime FROM artwork WHERE hash = ({sql})"))?
        .query_row([id], |r| Ok((r.get(0)?, r.get(1)?)))
        .or_not_found("Artwork")
}
