//! Libraries, scanning and the folder picker.

use std::path::{Path, PathBuf};

use axum::{Json, extract::State, http::StatusCode};
use rusqlite::Connection;
use sable_core_ext::{paths::is_ignored_system_entry, strings::natural_cmp_case_insensitive};
use serde::Deserialize;
use serde_json::{Value, json};

use super::extract::{Body, OptionalBody, Params, PathId};
use crate::{
    auth::Admin,
    db::{self, write_tx},
    error::{ApiError, ApiResult, OrNotFound},
    models::{Id, Library, LibraryKind},
    scanner::{self, ScanStatus},
    state::AppState,
};

#[derive(Deserialize)]
pub struct NewLibrary {
    name: String,
    kind: LibraryKind,
    path: String,
}

const LIBRARY_SELECT: &str = "SELECT l.id, l.name, l.kind, l.path, l.last_scan_at,
         (SELECT count(*) FROM media_items m WHERE m.library_id = l.id) + (SELECT count(*) FROM tracks t WHERE t.library_id = l.id)
     FROM libraries l";

fn library_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Library> {
    Ok(Library {
        id: r.get(0)?,
        name: r.get(1)?,
        kind: r.get(2)?,
        path: r.get(3)?,
        last_scan_at: r.get(4)?,
        item_count: r.get(5)?,
    })
}

pub fn insert_library(conn: &Connection, new: &NewLibrary) -> ApiResult<Library> {
    let name = new.name.trim();
    if name.is_empty() || name.chars().count() > 100 {
        return Err(ApiError::bad_request("The library name must be between 1 and 100 characters"));
    }
    let path = Path::new(new.path.trim());
    let unusable = || ApiError::bad_request(format!("{} is not a folder Bopfin can read", path.display()));
    if !path.is_absolute() {
        return Err(ApiError::bad_request("The library path must be absolute"));
    }
    let path = path.canonicalize().map_err(|_| unusable())?;
    std::fs::read_dir(&path).map_err(|_| unusable())?;
    let path = path.to_str().ok_or_else(unusable)?;
    let inserted = conn.execute(
        "INSERT OR IGNORE INTO libraries (name, kind, path, created_at) VALUES (?1, ?2, ?3, ?4)",
        (name, new.kind.as_str(), path, db::now()),
    )?;
    if inserted == 0 {
        return Err(ApiError::conflict("library_exists", format!("{path} is already a library")));
    }
    let id = conn.last_insert_rowid();
    Ok(conn.query_row(&format!("{LIBRARY_SELECT} WHERE l.id = ?1"), [id], library_row)?)
}

pub async fn list(State(app): State<AppState>) -> ApiResult<Json<Value>> {
    let libraries: Vec<Library> = app
        .db
        .call(|conn| {
            let mut stmt = conn.prepare_cached(&format!("{LIBRARY_SELECT} ORDER BY l.id"))?;
            Ok(stmt.query_map([], library_row)?.collect::<Result<_, _>>()?)
        })
        .await?;
    Ok(Json(json!({ "libraries": libraries })))
}

pub async fn create(
    _: Admin,
    State(app): State<AppState>,
    Body(request): Body<NewLibrary>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let library = app.db.call(move |conn| insert_library(conn, &request)).await?;
    scanner::start(&app, Some(library.id.0));
    Ok((StatusCode::CREATED, Json(json!({ "library": library }))))
}

pub async fn remove(_: Admin, State(app): State<AppState>, PathId(id): PathId<Id>) -> ApiResult<StatusCode> {
    app.db
        .call(move |conn| {
            let tx = write_tx(conn)?;
            if tx.execute("DELETE FROM libraries WHERE id = ?1", [id])? == 0 {
                return Err(ApiError::not_found("Library"));
            }
            scanner::refresh_artists(&tx)?;
            tx.commit()?;
            Ok(StatusCode::NO_CONTENT)
        })
        .await
}

#[derive(Default, Deserialize)]
pub struct ScanRequest {
    library_id: Option<Id>,
    /// Look posters, backdrops and descriptions up online again, also for items that were
    /// looked up before.
    #[serde(default)]
    refresh_metadata: bool,
}

pub async fn scan(
    _: Admin,
    State(app): State<AppState>,
    OptionalBody(request): OptionalBody<ScanRequest>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    if let Some(id) = request.library_id {
        app.db
            .call(move |conn| {
                conn.query_row("SELECT 1 FROM libraries WHERE id = ?1", [id], |_| Ok(())).or_not_found("Library")
            })
            .await?;
    }
    let job = request.library_id.map(|id| id.0);
    if request.refresh_metadata {
        let app = app.clone();
        tokio::task::spawn_blocking(move || scanner::refresh_metadata(&app, job)).await??;
    } else {
        scanner::start(&app, job);
    }
    Ok((StatusCode::ACCEPTED, Json(json!({ "started": true }))))
}

pub async fn scan_status(State(app): State<AppState>) -> Json<ScanStatus> {
    Json(app.scan.status())
}

#[derive(Deserialize)]
pub struct BrowseQuery {
    path: Option<String>,
}

/// Lists folders only: this exists to pick a library root, not to look at files.
pub async fn browse(_: Admin, Params(query): Params<BrowseQuery>) -> ApiResult<Json<Value>> {
    let path = PathBuf::from(query.path.filter(|p| !p.is_empty()).unwrap_or_else(|| "/".into()));
    if !path.is_absolute() {
        return Err(ApiError::bad_request("path must be absolute"));
    }
    tokio::task::spawn_blocking(move || {
        let denied = |err: std::io::Error| match err.kind() {
            std::io::ErrorKind::PermissionDenied => ApiError::forbidden("Bopfin is not allowed to read this folder"),
            _ => ApiError::not_found("Folder"),
        };
        let path = path.canonicalize().map_err(denied)?;
        let mut entries: Vec<(String, String)> = std::fs::read_dir(&path)
            .map_err(denied)?
            .flatten()
            .filter(|entry| entry.path().is_dir())
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok().filter(|n| !is_ignored_system_entry(n))?;
                Some((name, entry.path().to_str()?.to_owned()))
            })
            .collect();
        entries.sort_by(|a, b| natural_cmp_case_insensitive(&a.0, &b.0));
        let entries: Vec<Value> =
            entries.into_iter().map(|(name, path)| json!({ "name": name, "path": path, "is_dir": true })).collect();
        Ok(Json(json!({
            "path": path.to_string_lossy(),
            "parent": path.parent().map(Path::to_string_lossy),
            "entries": entries,
        })))
    })
    .await?
}
