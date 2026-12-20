//! Playlists. Each belongs to one user and is invisible to everybody else.

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use rusqlite::Connection;
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};

use super::extract::{Body, PathId};
use crate::{
    auth::AuthUser,
    db::{self, write_tx},
    error::{ApiError, ApiResult},
    models::Id,
    queries,
    state::AppState,
};

const MAX_ITEMS_PER_REQUEST: usize = 10_000;

fn valid_name(name: &str) -> ApiResult<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 200 {
        return Err(ApiError::bad_request("The playlist name must be between 1 and 200 characters"));
    }
    Ok(name.to_owned())
}

fn valid_description(text: Option<String>) -> ApiResult<Option<String>> {
    match text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()) {
        Some(text) if text.chars().count() > 2000 => {
            Err(ApiError::bad_request("The description must not be longer than 2000 characters"))
        }
        text => Ok(text),
    }
}

pub async fn list(user: AuthUser, State(app): State<AppState>) -> ApiResult<Json<Value>> {
    let playlists = app.db.call(move |conn| queries::playlists(conn, user.id())).await?;
    Ok(Json(json!({ "playlists": playlists })))
}

#[derive(Deserialize)]
pub struct NewPlaylist {
    name: String,
    description: Option<String>,
}

pub async fn create(
    user: AuthUser,
    State(app): State<AppState>,
    Body(request): Body<NewPlaylist>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let name = valid_name(&request.name)?;
    let description = valid_description(request.description)?;
    let playlist = app
        .db
        .call(move |conn| {
            conn.execute(
                "INSERT INTO playlists (user_id, name, description, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
                (user.id(), name, description, db::now()),
            )?;
            let id = Id(conn.last_insert_rowid());
            queries::playlist(conn, user.id(), id)
        })
        .await?;
    Ok((StatusCode::CREATED, Json(json!({ "playlist": playlist }))))
}

pub async fn get(user: AuthUser, State(app): State<AppState>, PathId(id): PathId<Id>) -> ApiResult<Json<Value>> {
    app.db
        .call(move |conn| {
            let playlist = queries::playlist(conn, user.id(), id)?;
            let tracks = queries::playlist_tracks(conn, user.id(), id)?;
            Ok(Json(json!({ "playlist": playlist, "tracks": tracks })))
        })
        .await
}

#[derive(Deserialize)]
pub struct PlaylistPatch {
    name: Option<String>,
    /// `null` clears the description, leaving the field out keeps it.
    #[serde(default, deserialize_with = "present")]
    description: Option<Option<String>>,
}

fn present<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Option<String>>, D::Error> {
    Option::deserialize(d).map(Some)
}

pub async fn update(
    user: AuthUser,
    State(app): State<AppState>,
    PathId(id): PathId<Id>,
    Body(patch): Body<PlaylistPatch>,
) -> ApiResult<Json<Value>> {
    let name = patch.name.as_deref().map(valid_name).transpose()?;
    let description = patch.description.map(valid_description).transpose()?;
    app.db
        .call(move |conn| {
            queries::require_playlist(conn, user.id(), id)?;
            conn.execute(
                "UPDATE playlists SET name = coalesce(?2, name),
                     description = CASE WHEN ?3 THEN ?4 ELSE description END, updated_at = ?5 WHERE id = ?1",
                (id, name, description.is_some(), description.flatten(), db::now()),
            )?;
            Ok(Json(json!({ "playlist": queries::playlist(conn, user.id(), id)? })))
        })
        .await
}

pub async fn remove(user: AuthUser, State(app): State<AppState>, PathId(id): PathId<Id>) -> ApiResult<StatusCode> {
    app.db
        .call(move |conn| {
            queries::require_playlist(conn, user.id(), id)?;
            conn.execute("DELETE FROM playlists WHERE id = ?1", [id])?;
            Ok(StatusCode::NO_CONTENT)
        })
        .await
}

fn touch(conn: &Connection, id: Id) -> rusqlite::Result<usize> {
    conn.execute("UPDATE playlists SET updated_at = ?2 WHERE id = ?1", (id, db::now()))
}

#[derive(Deserialize)]
pub struct AddItems {
    track_ids: Vec<Id>,
}

/// Appends tracks in the given order; those already in the playlist stay where they are.
pub async fn add_items(
    user: AuthUser,
    State(app): State<AppState>,
    PathId(id): PathId<Id>,
    Body(request): Body<AddItems>,
) -> ApiResult<StatusCode> {
    if request.track_ids.len() > MAX_ITEMS_PER_REQUEST {
        return Err(ApiError::bad_request(format!("At most {MAX_ITEMS_PER_REQUEST} tracks can be added at once")));
    }
    app.db
        .call(move |conn| {
            let tx = write_tx(conn)?;
            queries::require_playlist(&tx, user.id(), id)?;
            let ids = serde_json::to_string(&request.track_ids.iter().map(|t| t.0).collect::<Vec<_>>())?;
            let unknown: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM json_each(?1) WHERE value NOT IN (SELECT id FROM tracks))",
                [&ids],
                |r| r.get(0),
            )?;
            if unknown {
                return Err(ApiError::not_found("Track"));
            }
            tx.execute(
                "INSERT OR IGNORE INTO playlist_items (playlist_id, track_id, position)
                 SELECT ?1, value, key + 1 + (SELECT coalesce(max(position), 0) FROM playlist_items WHERE playlist_id = ?1)
                 FROM json_each(?2) ORDER BY key",
                (id, &ids),
            )?;
            touch(&tx, id)?;
            tx.commit()?;
            Ok(StatusCode::NO_CONTENT)
        })
        .await
}

pub async fn remove_item(
    user: AuthUser,
    State(app): State<AppState>,
    Path((id, track)): Path<(String, String)>,
) -> ApiResult<StatusCode> {
    let parse = |s: &str| s.parse::<Id>().map_err(|_| ApiError::not_found("Playlist item"));
    let (id, track) = (parse(&id)?, parse(&track)?);
    app.db
        .call(move |conn| {
            queries::require_playlist(conn, user.id(), id)?;
            let removed =
                conn.execute("DELETE FROM playlist_items WHERE playlist_id = ?1 AND track_id = ?2", (id, track))?;
            if removed == 0 {
                return Err(ApiError::not_found("Playlist item"));
            }
            touch(conn, id)?;
            Ok(StatusCode::NO_CONTENT)
        })
        .await
}
