//! Tracks, albums, artists, shuffle and the unified search.

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{Value, json};

use super::extract::{MAX_PAGE, OptionalBody, Params, PathId, blank, flag, range};
use crate::{
    auth::AuthUser,
    db,
    error::{ApiError, ApiResult, OrNotFound},
    models::{Album, Artist, Id, Page, Track},
    queries::{self, ALBUM_ORDER, Filter},
    shuffle::{Mode, ShufflePage, ShuffleRequest},
    state::AppState,
};

pub async fn stats(State(app): State<AppState>) -> ApiResult<Json<Value>> {
    app.db
        .call(|conn| {
            let genres: Vec<Value> = conn
                .prepare_cached(
                    "SELECT genre, count(*) FROM tracks WHERE genre IS NOT NULL
                     GROUP BY genre ORDER BY count(*) DESC, genre",
                )?
                .query_map([], |r| Ok(json!({ "name": r.get::<_, String>(0)?, "count": r.get::<_, i64>(1)? })))?
                .collect::<Result<_, _>>()?;
            let stats = conn
                .prepare_cached(
                    "SELECT count(*), coalesce(sum(duration_sec), 0.0), coalesce(sum(file_size), 0),
                         coalesce(sum(lossless), 0), (SELECT count(*) FROM albums), (SELECT count(*) FROM artists)
                     FROM tracks",
                )?
                .query_row([], |r| {
                    Ok(json!({
                        "total_tracks": r.get::<_, i64>(0)?,
                        "total_duration_sec": r.get::<_, f64>(1)?,
                        "total_size_bytes": r.get::<_, i64>(2)?,
                        "lossless_tracks": r.get::<_, i64>(3)?,
                        "total_albums": r.get::<_, i64>(4)?,
                        "total_artists": r.get::<_, i64>(5)?,
                        "genres": genres,
                    }))
                })?;
            Ok(Json(stats))
        })
        .await
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum TrackSort {
    #[default]
    #[serde(alias = "")]
    Title,
    Artist,
    Album,
    Added,
    Year,
    Plays,
}

#[derive(Deserialize)]
pub struct TrackQuery {
    #[serde(default, deserialize_with = "blank")]
    q: Option<String>,
    #[serde(default, deserialize_with = "blank")]
    artist_id: Option<Id>,
    #[serde(default, deserialize_with = "blank")]
    album_id: Option<Id>,
    #[serde(default, deserialize_with = "blank")]
    genre: Option<String>,
    #[serde(default, deserialize_with = "flag")]
    lossless: bool,
    #[serde(default, deserialize_with = "flag")]
    favorite: bool,
    #[serde(default)]
    sort: TrackSort,
    #[serde(default, deserialize_with = "blank")]
    limit: Option<usize>,
    #[serde(default, deserialize_with = "blank")]
    offset: Option<usize>,
}

pub async fn tracks(
    user: AuthUser,
    State(app): State<AppState>,
    Params(query): Params<TrackQuery>,
) -> ApiResult<Json<Page<Track>>> {
    let mut filter = Filter::new(user.id());
    filter.search("t.id", "tracks_fts", query.q.as_deref());
    filter.artist(query.artist_id);
    filter.eq("t.album_id", query.album_id);
    filter.eq("t.genre", query.genre);
    if query.lossless {
        filter.push("t.lossless = 1");
    }
    if query.favorite {
        filter.push(queries::FAVORITE_TRACK);
    }
    let order = match query.sort {
        TrackSort::Title => "t.sort_title COLLATE NOCASE, t.id",
        TrackSort::Artist => "t.artist COLLATE NOCASE, t.album COLLATE NOCASE, t.disc_number, t.track_number, t.id",
        TrackSort::Album => "t.album COLLATE NOCASE, t.album_id, t.disc_number, t.track_number, t.id",
        TrackSort::Added => "t.added_at DESC, t.id DESC",
        TrackSort::Year => "t.year DESC, t.id",
        TrackSort::Plays => "coalesce(y.play_count, 0) DESC, t.sort_title COLLATE NOCASE, t.id",
    };
    let range = range(query.limit, query.offset, 100);
    app.db.call(move |conn| queries::tracks_page(conn, filter, order, range)).await.map(Json)
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum AlbumSort {
    #[default]
    #[serde(alias = "")]
    Title,
    Artist,
    Year,
    Added,
}

#[derive(Deserialize)]
pub struct AlbumQuery {
    #[serde(default, deserialize_with = "blank")]
    q: Option<String>,
    #[serde(default, deserialize_with = "blank")]
    artist_id: Option<Id>,
    #[serde(default, deserialize_with = "blank")]
    genre: Option<String>,
    #[serde(default)]
    sort: AlbumSort,
    #[serde(default, deserialize_with = "blank")]
    limit: Option<usize>,
    #[serde(default, deserialize_with = "blank")]
    offset: Option<usize>,
}

pub async fn albums(
    user: AuthUser,
    State(app): State<AppState>,
    Params(query): Params<AlbumQuery>,
) -> ApiResult<Json<Page<Album>>> {
    let mut filter = Filter::new(user.id());
    filter.search("a.id", "albums_fts", query.q.as_deref());
    filter.eq("a.artist_id", query.artist_id);
    if let Some(genre) = query.genre {
        // An album's own genre is just the most common one among its tracks.
        let arg = filter.bind(genre);
        filter.push(format!("EXISTS (SELECT 1 FROM tracks t WHERE t.album_id = a.id AND t.genre = {arg})"));
    }
    let order = match query.sort {
        AlbumSort::Title => "a.sort_title COLLATE NOCASE, a.id",
        AlbumSort::Artist => "a.artist COLLATE NOCASE, a.year, a.sort_title COLLATE NOCASE, a.id",
        AlbumSort::Year => "a.year DESC, a.sort_title COLLATE NOCASE, a.id",
        AlbumSort::Added => "a.added_at DESC, a.id DESC",
    };
    let range = range(query.limit, query.offset, 60);
    app.db.call(move |conn| queries::albums_page(conn, filter, order, range)).await.map(Json)
}

pub async fn album(user: AuthUser, State(app): State<AppState>, PathId(id): PathId<Id>) -> ApiResult<Json<Value>> {
    app.db
        .call(move |conn| {
            let album = queries::albums_by_ids(conn, &[id.0])?.pop().ok_or_else(|| ApiError::not_found("Album"))?;
            let tracks = queries::tracks_where(conn, user.id(), "t.album_id = ?2", id, ALBUM_ORDER)?;
            Ok(Json(json!({ "album": album, "tracks": tracks })))
        })
        .await
}

#[derive(Deserialize)]
pub struct ArtistQuery {
    #[serde(default, deserialize_with = "blank")]
    q: Option<String>,
    #[serde(default, deserialize_with = "blank")]
    limit: Option<usize>,
    #[serde(default, deserialize_with = "blank")]
    offset: Option<usize>,
}

pub async fn artists(
    user: AuthUser,
    State(app): State<AppState>,
    Params(query): Params<ArtistQuery>,
) -> ApiResult<Json<Page<Artist>>> {
    let mut filter = Filter::new(user.id());
    filter.search("r.id", "artists_fts", query.q.as_deref());
    let range = range(query.limit, query.offset, 60);
    app.db
        .call(move |conn| queries::artists_page(conn, filter, "r.sort_name COLLATE NOCASE, r.id", range))
        .await
        .map(Json)
}

pub async fn artist(user: AuthUser, State(app): State<AppState>, PathId(id): PathId<Id>) -> ApiResult<Json<Value>> {
    app.db
        .call(move |conn| {
            let artist = queries::artists_by_ids(conn, &[id.0])?.pop().ok_or_else(|| ApiError::not_found("Artist"))?;
            let tracks = queries::tracks_where(
                conn,
                user.id(),
                "(t.artist_id = ?2 OR t.album_artist_id = ?2)",
                id,
                &format!("t.year DESC, t.album COLLATE NOCASE, t.album_id, {ALBUM_ORDER}"),
            )?;
            Ok(Json(json!({ "artist": artist, "albums": queries::albums_of_artist(conn, id)?, "tracks": tracks })))
        })
        .await
}

fn require_track(conn: &Connection, id: Id) -> ApiResult<()> {
    conn.prepare_cached("SELECT 1 FROM tracks WHERE id = ?1")?.query_row([id], |_| Ok(())).or_not_found("Track")
}

pub async fn scrobble(user: AuthUser, State(app): State<AppState>, PathId(id): PathId<Id>) -> ApiResult<StatusCode> {
    app.db.call(move |conn| count_play(conn, user.id(), id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Counts a track as played once more.
pub(crate) fn count_play(conn: &Connection, user_id: i64, id: Id) -> ApiResult<()> {
    require_track(conn, id)?;
    conn.execute(
        "INSERT INTO track_plays (user_id, track_id, play_count, last_played_at) VALUES (?1, ?2, 1, ?3)
         ON CONFLICT (user_id, track_id) DO UPDATE SET play_count = play_count + 1,
             last_played_at = excluded.last_played_at",
        (user_id, id, db::now()),
    )?;
    Ok(())
}

pub async fn add_favorite(
    user: AuthUser,
    State(app): State<AppState>,
    PathId(id): PathId<Id>,
) -> ApiResult<StatusCode> {
    app.db.call(move |conn| set_favorite(conn, user.id(), id, true)).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn remove_favorite(
    user: AuthUser,
    State(app): State<AppState>,
    PathId(id): PathId<Id>,
) -> ApiResult<StatusCode> {
    app.db.call(move |conn| set_favorite(conn, user.id(), id, false)).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Adds a track to the favorites of a user, or removes it.
pub(crate) fn set_favorite(conn: &Connection, user_id: i64, id: Id, favorite: bool) -> ApiResult<()> {
    if favorite {
        require_track(conn, id)?;
        conn.execute(
            "INSERT OR IGNORE INTO track_favorites (user_id, track_id, created_at) VALUES (?1, ?2, ?3)",
            (user_id, id, db::now()),
        )?;
    } else {
        conn.execute("DELETE FROM track_favorites WHERE user_id = ?1 AND track_id = ?2", (user_id, id))?;
    }
    Ok(())
}

// --- Shuffle ------------------------------------------------------------------------

pub async fn shuffle(
    user: AuthUser,
    State(app): State<AppState>,
    OptionalBody(request): OptionalBody<ShuffleRequest>,
) -> ApiResult<Json<ShufflePage>> {
    let (limit, _) = range(request.limit, None, 100);
    let state = app.clone();
    app.db.call(move |conn| state.shuffle.create(conn, user.id(), request, limit)).await.map(Json)
}

#[derive(Deserialize)]
pub struct ShufflePageQuery {
    #[serde(default, deserialize_with = "blank")]
    offset: Option<usize>,
    #[serde(default, deserialize_with = "blank")]
    limit: Option<usize>,
}

pub async fn shuffle_page(
    user: AuthUser,
    State(app): State<AppState>,
    Path(session): Path<String>,
    Params(query): Params<ShufflePageQuery>,
) -> ApiResult<Json<ShufflePage>> {
    let (limit, offset) = range(query.limit, query.offset, 100);
    let state = app.clone();
    app.db.call(move |conn| state.shuffle.page(conn, user.id(), &session, offset, limit)).await.map(Json)
}

#[derive(Default, Deserialize)]
pub struct ReshuffleRequest {
    mode: Option<Mode>,
    keep_current_track_id: Option<Id>,
    limit: Option<usize>,
}

pub async fn reshuffle(
    user: AuthUser,
    State(app): State<AppState>,
    Path(session): Path<String>,
    OptionalBody(request): OptionalBody<ReshuffleRequest>,
) -> ApiResult<Json<ShufflePage>> {
    let (limit, _) = range(request.limit, None, 100);
    let state = app.clone();
    app.db
        .call(move |conn| {
            state.shuffle.reshuffle(conn, user.id(), &session, request.mode, request.keep_current_track_id, limit)
        })
        .await
        .map(Json)
}

// --- Search -------------------------------------------------------------------------

#[derive(Deserialize)]
pub struct SearchQuery {
    #[serde(default)]
    q: String,
    #[serde(default, deserialize_with = "blank")]
    limit: Option<usize>,
}

pub async fn search(
    user: AuthUser,
    State(app): State<AppState>,
    Params(query): Params<SearchQuery>,
) -> ApiResult<Json<Value>> {
    let Some(text) = db::fts_query(&query.q) else {
        return Ok(Json(json!({ "movies": [], "shows": [], "tracks": [], "albums": [], "artists": [] })));
    };
    let limit = query.limit.unwrap_or(20).clamp(1, MAX_PAGE) as i64;
    app.db
        .call(move |conn| {
            // Best matches first; a hit in the title outweighs one in the description.
            let find = |fts: &str, weights: &str, only: &str| {
                let sql = format!(
                    "SELECT rowid FROM {fts} WHERE {fts} MATCH ?1 {only} ORDER BY bm25({fts}, {weights}), rowid LIMIT ?2"
                );
                queries::id_list(conn, &sql, (&text, limit))
            };
            let movies = find(
                "media_fts",
                "10.0, 2.0, 1.0",
                "AND rowid IN (SELECT id FROM media_items WHERE kind = 'movie')",
            )?;
            Ok(Json(json!({
                "movies": queries::media_by_ids(conn, user.id(), &movies)?,
                "shows": queries::shows_by_ids(conn, &find("shows_fts", "10.0, 2.0, 1.0", "")?)?,
                "tracks": queries::tracks_by_ids(conn, user.id(), &find("tracks_fts", "10.0, 5.0, 3.0, 2.0", "")?)?,
                "albums": queries::albums_by_ids(conn, &find("albums_fts", "10.0, 5.0", "")?)?,
                "artists": queries::artists_by_ids(conn, &find("artists_fts", "1.0", "")?)?,
            })))
        })
        .await
}
