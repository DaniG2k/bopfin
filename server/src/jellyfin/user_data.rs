//! What a user has watched, heard and liked. Everything ends up in the same tables that
//! `/api/v1` uses, by the same functions.

use axum::{
    Json,
    extract::State,
    http::{Method, StatusCode},
};
use rusqlite::Connection;
use serde::Deserialize;

use super::{
    browse::{ItemPath, item_in, path_id},
    dto::UserData,
    hls::Stream,
    id::ItemId,
    items::{self, Loader},
    query::{Body, Params},
    system::secs,
};
use crate::{
    api::{
        cinema::{self, ProgressRequest},
        music,
    },
    auth::AuthUser,
    db::write_tx,
    error::{ApiError, ApiResult},
    models::Id,
    queries,
    state::AppState,
};

fn load(app: &AppState, conn: &Connection, user_id: i64, id: ItemId) -> ApiResult<UserData> {
    let loader = Loader { conn, jellyfin: &app.jellyfin, user_id, with_sources: false };
    Ok(items::load_one(&loader, id)?.user_data)
}

pub async fn show(user: AuthUser, State(app): State<AppState>, path: ItemPath) -> ApiResult<Json<UserData>> {
    let id = item_in(&path)?;
    let state = app.clone();
    app.db.call(move |conn| load(&state, conn, user.id(), id)).await.map(Json)
}

/// `POST` marks an item and everything below it as played, `DELETE` as not played.
pub async fn set_played(
    user: AuthUser,
    State(app): State<AppState>,
    method: Method,
    path: ItemPath,
) -> ApiResult<Json<UserData>> {
    let id = item_in(&path)?;
    let played = method == Method::POST;
    let state = app.clone();
    let change = move |conn: &mut Connection| {
        let tx = write_tx(conn)?;
        let request = ProgressRequest { completed: Some(played), ..ProgressRequest::default() };
        let mut tracks = Vec::new();
        for item in items::playable(&tx, id)? {
            match item {
                ItemId::Track(id) => tracks.push(id),
                ItemId::Movie(id) | ItemId::Episode(id) => {
                    cinema::save_progress(&tx, user.id(), Id(id), &request)?;
                }
                _ => {}
            }
        }
        set_tracks_played(&tx, user.id(), &tracks, played)?;
        let user_data = load(&state, &tx, user.id(), id)?;
        tx.commit()?;
        Ok(user_data)
    };
    app.db.call(change).await.map(Json)
}

fn set_tracks_played(conn: &Connection, user_id: i64, ids: &[i64], played: bool) -> ApiResult<()> {
    if played {
        for track in queries::tracks_by_ids(conn, user_id, ids)?.iter().filter(|track| track.play_count == 0) {
            music::count_play(conn, user_id, track.id)?;
        }
    } else {
        conn.execute(
            "DELETE FROM track_plays WHERE user_id = ?1 AND track_id IN (SELECT value FROM json_each(?2))",
            (user_id, serde_json::to_string(ids)?),
        )?;
    }
    Ok(())
}

/// `POST` adds an item to the favorites, `DELETE` removes it.
pub async fn set_favorite(
    user: AuthUser,
    State(app): State<AppState>,
    method: Method,
    path: ItemPath,
) -> ApiResult<Json<UserData>> {
    let id = item_in(&path)?;
    let favorite = method == Method::POST;
    let state = app.clone();
    let change = move |conn: &mut Connection| {
        match id {
            ItemId::Movie(_) | ItemId::Episode(_) => {
                cinema::set_favorite(conn, user.id(), items::media_row(conn, id)?, favorite)?;
            }
            ItemId::Track(track) => music::set_favorite(conn, user.id(), Id(track), favorite)?,
            _ => return Err(ApiError::bad_request("Only films, episodes and tracks can be favorites")),
        }
        load(&state, conn, user.id(), id)
    };
    app.db.call(change).await.map(Json)
}

// --- Reports from players -----------------------------------------------------------

/// What players send when they start, every few seconds after that, and when they stop.
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Report {
    itemid: Option<String>,
    /// Some players send fractions.
    positionticks: Option<f64>,
    playsessionid: Option<String>,
    failed: Option<bool>,
}

impl Report {
    fn item(&self) -> ApiResult<ItemId> {
        path_id(self.itemid.as_deref().unwrap_or_default())
    }

    /// Where playback is, if the player says so. The beginning is a position like any other.
    fn position_sec(&self) -> Option<f64> {
        self.positionticks.map(secs).filter(|at| at.is_finite() && *at >= 0.0)
    }
}

pub async fn progress(
    user: AuthUser,
    State(app): State<AppState>,
    Body(report): Body<Report>,
) -> ApiResult<StatusCode> {
    save(&app, &user, &report).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn stopped(user: AuthUser, State(app): State<AppState>, Body(report): Body<Report>) -> ApiResult<StatusCode> {
    // First of all, whatever else is in the report.
    if let Some(session) = report.playsessionid.as_deref().filter(|id| !id.is_empty()) {
        let is_meant = |stream: &Stream| stream.play_session.as_deref() == Some(session);
        let streams = &app.jellyfin.streams;
        streams.close(&app, user.id(), |stream| is_meant(stream) && !stream.is_audio()).await;
        // Music players report the end of a track even if they are going to repeat it, for
        // which they do not load its playlist again.
        streams.rest(&app, user.id(), |stream| is_meant(stream) && stream.is_audio()).await;
    }
    if report.failed == Some(true) {
        return Ok(StatusCode::NO_CONTENT);
    }
    match report.item()? {
        ItemId::Track(track) => {
            let position = report.position_sec();
            app.db.call(move |conn| count_if_heard(conn, user.id(), track, position)).await?;
        }
        _ => save(&app, &user, &report).await?,
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn save(app: &AppState, user: &AuthUser, report: &Report) -> ApiResult<()> {
    let id = report.item()?;
    // The beginning says nothing about a video: players report it before they have jumped to
    // where the user left off, and saving it would forget that place.
    let position = report.position_sec().filter(|at| *at > 0.0);
    // Tracks have no position to come back to.
    let (ItemId::Movie(_) | ItemId::Episode(_), Some(position_sec)) = (id, position) else {
        return Ok(());
    };
    let user_id = user.id();
    app.db
        .call(move |conn| {
            let request = ProgressRequest { position_sec, ..ProgressRequest::default() };
            cinema::save_progress(conn, user_id, items::media_row(conn, id)?, &request)
        })
        .await
}

/// The rule of the web interface: a play counts after 30 seconds or half of the track. A
/// player that does not say how far it got is given the benefit of the doubt.
fn count_if_heard(conn: &Connection, user_id: i64, track: i64, position: Option<f64>) -> ApiResult<()> {
    let found = queries::tracks_by_ids(conn, user_id, &[track])?.pop().ok_or_else(|| ApiError::not_found("Track"))?;
    let enough = if found.duration_sec > 0.0 { (found.duration_sec / 2.0).min(30.0) } else { 30.0 };
    if position.is_none_or(|at| at >= enough) { music::count_play(conn, user_id, found.id) } else { Ok(()) }
}

/// Ends the transcodes of a player, by its play session or else by its device.
pub async fn stop_encodings(user: AuthUser, State(app): State<AppState>, params: Params) -> StatusCode {
    let (session, device) = (params.get("playsessionid"), params.get("deviceid"));
    let is_meant = |stream: &Stream| match (session, device) {
        (Some(session), _) => stream.play_session.as_deref() == Some(session),
        (None, Some(device)) => stream.device_id.as_deref() == Some(device),
        (None, None) => false,
    };
    app.jellyfin.streams.close(&app, user.id(), is_meant).await;
    StatusCode::NO_CONTENT
}
