//! Movies, TV shows, progress and favorites.

use std::collections::HashMap;

use axum::{Json, extract::State, http::StatusCode};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::extract::{Body, Params, PathId, blank, range};
use crate::{
    auth::AuthUser,
    db,
    error::{ApiError, ApiResult, OrNotFound},
    models::{Id, MediaItem, Page, ShowId, ShowSummary},
    queries::{self, Filter},
    state::AppState,
};

const ROW: usize = 20;
const GENRE_ROWS: i64 = 8;
/// Beyond this share of the runtime only the credits are left.
const WATCHED: f64 = 0.93;

#[derive(Serialize)]
struct GenreRow {
    name: String,
    items: Vec<MediaItem>,
}

pub async fn home(user: AuthUser, State(app): State<AppState>) -> ApiResult<Json<Value>> {
    app.db.call(move |conn| build_home(conn, user.id())).await.map(Json)
}

fn build_home(conn: &Connection, user: i64) -> ApiResult<Value> {
    let limit = ROW as i64;
    let continue_ids = queries::id_list(conn, queries::CONTINUE_WATCHING, (user, limit))?;
    // For shows only the newest episode: a whole season would otherwise push out
    // everything else.
    let recent_ids = queries::id_list(
        conn,
        "SELECT id FROM (
             SELECT id, added_at, row_number() OVER (PARTITION BY coalesce(show_id, -id)
                 ORDER BY added_at DESC, season_number DESC, episode_number DESC, id DESC) rank FROM media_items)
         WHERE rank = 1 ORDER BY added_at DESC, id DESC LIMIT ?1",
        [limit],
    )?;
    let movie_ids = queries::id_list(
        conn,
        "SELECT id FROM media_items WHERE kind = 'movie' ORDER BY added_at DESC, id DESC LIMIT ?1",
        [limit],
    )?;
    let favorite_ids = queries::id_list(
        conn,
        "SELECT media_id FROM media_favorites WHERE user_id = ?1 ORDER BY created_at DESC, media_id DESC LIMIT ?2",
        (user, limit),
    )?;
    let genre_ids: Vec<(String, i64)> = conn
        .prepare_cached(
            "WITH tagged AS (
                 SELECT g.value genre, m.id,
                        row_number() OVER (PARTITION BY g.value ORDER BY m.added_at DESC, m.id DESC) rank,
                        count(*) OVER (PARTITION BY g.value) total
                 FROM media_items m, json_each(m.genres) g WHERE m.kind = 'movie'
             ), ranked AS (SELECT *, dense_rank() OVER (ORDER BY total DESC, genre) position FROM tagged)
             SELECT genre, id FROM ranked WHERE position <= ?1 AND rank <= ?2 ORDER BY position, rank",
        )?
        .query_map((GENRE_ROWS, limit), |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    // A different title every day, out of the latest ones that have a real backdrop.
    let hero_ids = queries::id_list(
        conn,
        "SELECT m.id FROM media_items m
         WHERE m.kind = 'movie' ORDER BY m.backdrop_art IS NULL, m.added_at DESC, m.id DESC LIMIT 10",
        [],
    )?;

    // Rows overlap a lot, so every item is loaded once for the whole page.
    let mut ids: Vec<i64> = [&continue_ids, &recent_ids, &movie_ids, &favorite_ids, &hero_ids]
        .into_iter()
        .flatten()
        .copied()
        .chain(genre_ids.iter().map(|g| g.1))
        .collect();
    ids.sort_unstable();
    ids.dedup();
    let items: HashMap<i64, MediaItem> =
        queries::media_by_ids(conn, user, &ids)?.into_iter().map(|item| (item.id.0, item)).collect();
    let pick = |ids: &[i64]| -> Vec<MediaItem> { ids.iter().filter_map(|id| items.get(id).cloned()).collect() };

    let mut genres: Vec<GenreRow> = Vec::new();
    for (name, id) in genre_ids {
        let Some(item) = items.get(&id).cloned() else { continue };
        match genres.last_mut().filter(|row| row.name == name) {
            Some(row) => row.items.push(item),
            None => genres.push(GenreRow { name, items: vec![item] }),
        }
    }
    let heroes = pick(&hero_ids);
    let day = chrono::Utc::now().timestamp() as usize / 86_400;
    let hero =
        if heroes.is_empty() { pick(&recent_ids).into_iter().next() } else { heroes.get(day % heroes.len()).cloned() };
    let shows = queries::shows_page(conn, Filter::new(user), SHOWS_BY_DATE, (ROW, 0))?.items;
    Ok(json!({
        "hero": hero,
        "continue_watching": pick(&continue_ids),
        "recently_added": pick(&recent_ids),
        "movies": pick(&movie_ids),
        "shows": shows,
        "genres": genres,
        "favorites": pick(&favorite_ids),
    }))
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum MovieSort {
    #[default]
    #[serde(alias = "")]
    Added,
    Title,
    Year,
    Rating,
    Random,
}

#[derive(Deserialize)]
pub struct MovieQuery {
    #[serde(default, deserialize_with = "blank")]
    q: Option<String>,
    #[serde(default, deserialize_with = "blank")]
    genre: Option<String>,
    #[serde(default, deserialize_with = "blank")]
    year: Option<i64>,
    #[serde(default)]
    sort: MovieSort,
    #[serde(default, deserialize_with = "blank")]
    limit: Option<usize>,
    #[serde(default, deserialize_with = "blank")]
    offset: Option<usize>,
}

pub async fn movies(
    user: AuthUser,
    State(app): State<AppState>,
    Params(query): Params<MovieQuery>,
) -> ApiResult<Json<Page<MediaItem>>> {
    let mut filter = Filter::new(user.id());
    filter.push("m.kind = 'movie'");
    filter.search("m.id", "media_fts", query.q.as_deref());
    filter.genre("m.genres", query.genre.as_deref());
    filter.eq("m.year", query.year);
    let random;
    let order = match query.sort {
        MovieSort::Added => "m.added_at DESC, m.id DESC",
        MovieSort::Title => "m.sort_title COLLATE NOCASE, m.id",
        MovieSort::Year => "m.year DESC, m.sort_title COLLATE NOCASE, m.id",
        MovieSort::Rating => "m.rating DESC, m.sort_title COLLATE NOCASE, m.id",
        MovieSort::Random => {
            // Constant for an hour, so that pages fit together without repeats.
            let seed = chrono::Utc::now().timestamp() / 3600 * 1000 + user.id();
            random = format!("seeded_rank(m.id, {seed}), m.id");
            &random
        }
    }
    .to_owned();
    let range = range(query.limit, query.offset, 50);
    app.db.call(move |conn| queries::media_page(conn, filter, &order, range)).await.map(Json)
}

const SHOWS_BY_DATE: &str = "latest DESC, s.id DESC";

#[derive(Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum ShowSort {
    #[default]
    #[serde(alias = "")]
    Added,
    Title,
    Year,
}

#[derive(Deserialize)]
pub struct ShowQuery {
    #[serde(default, deserialize_with = "blank")]
    q: Option<String>,
    #[serde(default, deserialize_with = "blank")]
    genre: Option<String>,
    #[serde(default)]
    sort: ShowSort,
    #[serde(default, deserialize_with = "blank")]
    limit: Option<usize>,
    #[serde(default, deserialize_with = "blank")]
    offset: Option<usize>,
}

pub async fn shows(
    user: AuthUser,
    State(app): State<AppState>,
    Params(query): Params<ShowQuery>,
) -> ApiResult<Json<Page<ShowSummary>>> {
    let mut filter = Filter::new(user.id());
    filter.search("s.id", "shows_fts", query.q.as_deref());
    filter.genre("s.genres", query.genre.as_deref());
    let order = match query.sort {
        ShowSort::Added => SHOWS_BY_DATE,
        ShowSort::Title => "s.sort_title COLLATE NOCASE, s.id",
        ShowSort::Year => "s.year DESC, s.sort_title COLLATE NOCASE, s.id",
    };
    let range = range(query.limit, query.offset, 50);
    app.db.call(move |conn| queries::shows_page(conn, filter, order, range)).await.map(Json)
}

#[derive(Serialize)]
struct Season {
    season_number: i64,
    episodes: Vec<MediaItem>,
}

pub async fn show(user: AuthUser, State(app): State<AppState>, PathId(id): PathId<ShowId>) -> ApiResult<Json<Value>> {
    app.db
        .call(move |conn| {
            let show = queries::shows_by_ids(conn, &[id.0])?.pop().ok_or_else(|| ApiError::not_found("Show"))?;
            let mut seasons: Vec<Season> = Vec::new();
            for episode in queries::episodes(conn, user.id(), id)? {
                let number = episode.season_number.unwrap_or(0);
                match seasons.last_mut().filter(|s| s.season_number == number) {
                    Some(season) => season.episodes.push(episode),
                    None => seasons.push(Season { season_number: number, episodes: vec![episode] }),
                }
            }
            Ok(Json(json!({ "show": show, "seasons": seasons })))
        })
        .await
}

pub async fn media(user: AuthUser, State(app): State<AppState>, PathId(id): PathId<Id>) -> ApiResult<Json<Value>> {
    app.db
        .call(move |conn| {
            let next = queries::id_list(conn, queries::NEXT_EPISODE, [id])?;
            let similar = queries::id_list(
                conn,
                "SELECT o.id FROM media_items o, json_each(o.genres) g
                 WHERE o.kind = 'movie' AND o.id != ?1 AND g.value IN (
                     SELECT value FROM media_items m, json_each(m.genres) WHERE m.id = ?1 AND m.kind = 'movie')
                 GROUP BY o.id ORDER BY count(*) DESC, o.rating DESC, o.id LIMIT 12",
                [id],
            )?;
            let ids: Vec<i64> = [id.0].into_iter().chain(next.iter().copied()).chain(similar).collect();
            let mut items = queries::media_by_ids(conn, user.id(), &ids)?.into_iter().peekable();
            let item = items.next_if(|item| item.id == id).ok_or_else(|| ApiError::not_found("Media item"))?;
            let next_episode = items.next_if(|item| next.contains(&item.id.0));
            Ok(Json(json!({
                "item": item,
                "streams": queries::streams(conn, id)?,
                "next_episode": next_episode,
                "similar": items.collect::<Vec<_>>(),
            })))
        })
        .await
}

#[derive(Deserialize)]
pub struct ProgressRequest {
    position_sec: f64,
    duration_sec: Option<f64>,
    completed: Option<bool>,
}

pub async fn set_progress(
    user: AuthUser,
    State(app): State<AppState>,
    PathId(id): PathId<Id>,
    Body(request): Body<ProgressRequest>,
) -> ApiResult<StatusCode> {
    let position = request.position_sec;
    if !position.is_finite() || position < 0.0 || request.duration_sec.is_some_and(|d| !d.is_finite() || d < 0.0) {
        return Err(ApiError::bad_request("position_sec and duration_sec must not be negative"));
    }
    app.db
        .call(move |conn| {
            let runtime: f64 = conn
                .prepare_cached("SELECT runtime_sec FROM media_items WHERE id = ?1")?
                .query_row([id], |r| r.get(0))
                .or_not_found("Media item")?;
            let duration = request.duration_sec.filter(|d| *d > 0.0).or((runtime > 0.0).then_some(runtime));
            let completed = request.completed.unwrap_or_else(|| duration.is_some_and(|d| position >= d * WATCHED));
            if position == 0.0 && !completed {
                // "Mark as unwatched".
                conn.execute("DELETE FROM media_progress WHERE user_id = ?1 AND media_id = ?2", (user.id(), id))?;
            } else {
                conn.prepare_cached(
                    "INSERT INTO media_progress (user_id, media_id, position_sec, duration_sec, completed, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                     ON CONFLICT (user_id, media_id) DO UPDATE SET position_sec = excluded.position_sec,
                         duration_sec = excluded.duration_sec, completed = excluded.completed, updated_at = excluded.updated_at",
                )?
                .execute((user.id(), id, position, duration, completed, db::now()))?;
            }
            Ok(StatusCode::NO_CONTENT)
        })
        .await
}

pub async fn add_favorite(
    user: AuthUser,
    State(app): State<AppState>,
    PathId(id): PathId<Id>,
) -> ApiResult<StatusCode> {
    app.db
        .call(move |conn| {
            conn.query_row("SELECT 1 FROM media_items WHERE id = ?1", [id], |_| Ok(())).or_not_found("Media item")?;
            conn.execute(
                "INSERT OR IGNORE INTO media_favorites (user_id, media_id, created_at) VALUES (?1, ?2, ?3)",
                (user.id(), id, db::now()),
            )?;
            Ok(StatusCode::NO_CONTENT)
        })
        .await
}

pub async fn remove_favorite(
    user: AuthUser,
    State(app): State<AppState>,
    PathId(id): PathId<Id>,
) -> ApiResult<StatusCode> {
    app.db
        .call(move |conn| {
            conn.execute("DELETE FROM media_favorites WHERE user_id = ?1 AND media_id = ?2", (user.id(), id))?;
            Ok(StatusCode::NO_CONTENT)
        })
        .await
}
