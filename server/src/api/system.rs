//! Status, setup, sessions, users and settings.

use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    extract::{Body, PathId},
    libraries::{NewLibrary, insert_library},
};
use crate::{
    auth::{self, Admin, AuthUser, ClientIp},
    db::write_tx,
    error::{ApiError, ApiResult},
    models::{Id, User},
    scanner,
    settings::{PublicSettings, Settings, SettingsPatch},
    state::AppState,
};

/// Setup is open to anyone, so once completed it stays closed, even without any users left.
fn is_initialized(conn: &Connection) -> rusqlite::Result<bool> {
    conn.prepare_cached(
        "SELECT EXISTS (SELECT 1 FROM settings WHERE key = 'initialized' AND value = '1')
             OR EXISTS (SELECT 1 FROM users)",
    )?
    .query_row([], |r| r.get(0))
}

#[derive(Serialize)]
struct Counts {
    movies: i64,
    shows: i64,
    episodes: i64,
    tracks: i64,
    albums: i64,
    artists: i64,
    libraries: i64,
}

pub async fn status(State(app): State<AppState>) -> ApiResult<Json<Value>> {
    let (initialized, counts) = app
        .db
        .call(|conn| {
            let counts = conn
                .prepare_cached(
                    "SELECT (SELECT count(*) FROM media_items WHERE kind = 'movie'), (SELECT count(*) FROM shows),
                         (SELECT count(*) FROM media_items WHERE kind = 'episode'), (SELECT count(*) FROM tracks),
                         (SELECT count(*) FROM albums), (SELECT count(*) FROM artists), (SELECT count(*) FROM libraries)",
                )?
                .query_row([], |r| {
                    Ok(Counts {
                        movies: r.get(0)?,
                        shows: r.get(1)?,
                        episodes: r.get(2)?,
                        tracks: r.get(3)?,
                        albums: r.get(4)?,
                        artists: r.get(5)?,
                        libraries: r.get(6)?,
                    })
                })?;
            Ok((is_initialized(conn)?, counts))
        })
        .await?;
    let server_name = app.settings.read().server_name.clone();
    Ok(Json(json!({
        "initialized": initialized,
        "version": crate::VERSION,
        "server_name": server_name,
        "hw_accel": app.known_hw_accel().as_str(),
        "ffmpeg_available": app.ffmpeg.available,
        "counts": counts,
    })))
}

/// `{ user, token }` plus the session cookie.
fn signed_in(status: StatusCode, user: &User, token: &str, headers: &HeaderMap) -> Response {
    (status, auth::session_cookies(token, headers), Json(json!({ "user": user, "token": token }))).into_response()
}

#[derive(Deserialize)]
pub struct SetupRequest {
    username: String,
    password: String,
    server_name: Option<String>,
    #[serde(default)]
    libraries: Vec<NewLibrary>,
}

pub async fn setup(
    State(app): State<AppState>,
    headers: HeaderMap,
    Body(request): Body<SetupRequest>,
) -> ApiResult<Response> {
    let done = || ApiError::conflict("already_initialized", "This server has already been set up");
    if app.db.call(|conn| Ok(is_initialized(conn)?)).await? {
        return Err(done());
    }
    let username = auth::validate_credentials(&request.username, &request.password)?;
    let mut settings = app.settings.read().clone();
    if let Some(name) = request.server_name.as_deref().filter(|n| !n.trim().is_empty()) {
        settings.set_server_name(name)?;
    }
    let hash = auth::hash_password(&app, request.password).await?;
    let saved = settings.clone();
    let has_libraries = !request.libraries.is_empty();
    let (user, token) = app
        .db
        .call(move |conn| {
            let tx = write_tx(conn)?;
            // Checked again under the write lock: only one request can win.
            if is_initialized(&tx)? {
                return Err(done());
            }
            let user = auth::insert_user(&tx, &username, &hash, "admin")?;
            tx.execute("INSERT OR REPLACE INTO settings (key, value) VALUES ('initialized', '1')", [])?;
            for library in &request.libraries {
                insert_library(&tx, library)?;
            }
            saved.save(&tx)?;
            let token = auth::create_session(&tx, user.id.0)?;
            tx.commit()?;
            Ok((user, token))
        })
        .await?;
    *app.settings.write() = settings;
    if has_libraries {
        scanner::start(&app, None);
    }
    Ok(signed_in(StatusCode::CREATED, &user, &token, &headers))
}

#[derive(Deserialize)]
pub struct LoginRequest {
    username: String,
    password: String,
}

pub async fn login(
    State(app): State<AppState>,
    ClientIp(client): ClientIp,
    headers: HeaderMap,
    Body(request): Body<LoginRequest>,
) -> ApiResult<Response> {
    app.login_limiter.attempt(client, &request.username)?;
    let username = request.username.trim().to_owned();
    let found = app
        .db
        .call(move |conn| {
            Ok(conn
                .query_row(
                    "SELECT id, username, role, created_at, password_hash FROM users WHERE username = ?1",
                    [username],
                    |r| Ok((auth::user_from_row(r)?, r.get::<_, String>(4)?)),
                )
                .optional()?)
        })
        .await?;
    let (user, hash) = found.unzip();
    let valid = auth::verify_password(&app, request.password, hash).await?;
    let Some(user) = user.filter(|_| valid) else {
        return Err(ApiError::new(StatusCode::UNAUTHORIZED, "invalid_credentials", "Wrong username or password"));
    };
    app.login_limiter.succeeded(client, &request.username);
    let id = user.id.0;
    let token = app.db.call(move |conn| Ok(auth::create_session(conn, id)?)).await?;
    Ok(signed_in(StatusCode::OK, &user, &token, &headers))
}

pub async fn logout(State(app): State<AppState>, headers: HeaderMap) -> ApiResult<Response> {
    let tokens = auth::tokens_from_headers(&headers);
    app.db.call(move |conn| Ok(tokens.iter().try_for_each(|token| auth::delete_session(conn, token))?)).await?;
    Ok((StatusCode::NO_CONTENT, auth::session_cookies("", &headers)).into_response())
}

pub async fn me(AuthUser(user): AuthUser) -> Json<Value> {
    Json(json!({ "user": user }))
}

pub async fn list_users(_: Admin, State(app): State<AppState>) -> ApiResult<Json<Value>> {
    let users: Vec<User> = app
        .db
        .call(|conn| {
            let mut stmt = conn.prepare_cached("SELECT id, username, role, created_at FROM users ORDER BY id")?;
            Ok(stmt.query_map([], auth::user_from_row)?.collect::<Result<_, _>>()?)
        })
        .await?;
    Ok(Json(json!({ "users": users })))
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Role {
    Admin,
    #[default]
    Member,
}

#[derive(Deserialize)]
pub struct NewUser {
    username: String,
    password: String,
    #[serde(default)]
    role: Role,
}

pub async fn create_user(
    _: Admin,
    State(app): State<AppState>,
    Body(request): Body<NewUser>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let username = auth::validate_credentials(&request.username, &request.password)?;
    let hash = auth::hash_password(&app, request.password).await?;
    let role = match request.role {
        Role::Admin => "admin",
        Role::Member => "member",
    };
    let user = app.db.call(move |conn| auth::insert_user(conn, &username, &hash, role)).await?;
    Ok((StatusCode::CREATED, Json(json!({ "user": user }))))
}

pub async fn delete_user(
    Admin(admin): Admin,
    State(app): State<AppState>,
    PathId(id): PathId<Id>,
) -> ApiResult<StatusCode> {
    if admin.id == id {
        return Err(ApiError::conflict("cannot_delete_self", "You cannot delete your own account"));
    }
    app.db
        .call(move |conn| {
            let tx = write_tx(conn)?;
            // Checked again under the write lock: two administrators may be deleting each
            // other, and then the second request comes from an account that is gone.
            let is_admin = "SELECT EXISTS (SELECT 1 FROM users WHERE id = ?1 AND role = 'admin')";
            if !tx.query_row(is_admin, [admin.id], |r| r.get(0))? {
                return Err(ApiError::conflict("not_admin", "You are no longer an administrator"));
            }
            let admin_left = "SELECT EXISTS (SELECT 1 FROM users WHERE id != ?1 AND role = 'admin')";
            if !tx.query_row(admin_left, [id], |r| r.get(0))? {
                return Err(ApiError::conflict("last_admin", "The last administrator cannot be deleted"));
            }
            if tx.execute("DELETE FROM users WHERE id = ?1", [id])? == 0 {
                return Err(ApiError::not_found("User"));
            }
            tx.commit()?;
            Ok(StatusCode::NO_CONTENT)
        })
        .await
}

pub async fn get_settings(_: Admin, State(app): State<AppState>) -> Json<PublicSettings> {
    Json(app.settings.read().public())
}

pub async fn update_settings(
    _: Admin,
    State(app): State<AppState>,
    Body(patch): Body<SettingsPatch>,
) -> ApiResult<Json<PublicSettings>> {
    let writer = app.clone();
    let settings = app
        .db
        .call(move |conn| {
            let tx = write_tx(conn)?;
            let mut settings = Settings::load(&tx)?;
            let old_key = settings.tmdb_api_key.clone();
            settings.apply(patch)?;
            settings.save(&tx)?;
            if settings.tmdb_api_key.is_some() && settings.tmdb_api_key != old_key {
                // Items that were looked up in vain get another chance.
                tx.execute_batch(
                    "UPDATE media_items SET tmdb_id = NULL WHERE tmdb_id = 0;
                     UPDATE shows SET tmdb_id = NULL WHERE tmdb_id = 0;",
                )?;
            }
            // Published before the commit releases the write lock, so that concurrent
            // updates cannot be applied in a different order than they are stored.
            *writer.settings.write() = settings.clone();
            tx.commit()?;
            Ok(settings)
        })
        .await?;
    Ok(Json(settings.public()))
}
